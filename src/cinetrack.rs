use crate::{EventInput, Store};
use chrono::DateTime;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug)]
pub struct CinetrackHistory {
    pub entry_key: String,
    pub instance_id: String,
    pub media_type: String,
    pub title: String,
    pub display_title: String,
    pub played_at: String,
    pub relative_url: String,
    pub source: Option<String>,
    pub media_id: Option<String>,
}

#[derive(Deserialize)]
struct HistoryPage {
    pagination: Pagination,
    results: Vec<RawHistory>,
}

#[derive(Deserialize)]
struct Pagination {
    total: usize,
}

#[derive(Deserialize)]
struct RawHistory {
    entry_key: Value,
    instance_id: Value,
    media_type: String,
    title: String,
    display_title: String,
    played_at_local: String,
    url: String,
    item: Option<Value>,
}

#[derive(Default, Deserialize, Serialize)]
struct CinetrackSyncState {
    backfill_complete: bool,
    offset: usize,
}

pub fn cinetrack_initial_offset(backfill_complete: bool, saved_offset: usize) -> usize {
    if backfill_complete { 0 } else { saved_offset }
}

pub fn cinetrack_page_should_continue(
    backfill_complete: bool,
    reached_existing: bool,
    offset: usize,
    total: usize,
) -> bool {
    offset < total && !(backfill_complete && reached_existing)
}

pub fn cinetrack_history_to_event(item: CinetrackHistory, public_url: &str) -> Option<EventInput> {
    let start_ms = DateTime::parse_from_rfc3339(&item.played_at)
        .ok()?
        .timestamp_millis();
    let title = if item.display_title.trim().is_empty() {
        item.title
    } else {
        item.display_title
    };
    let mut entities = vec![format!("media-type:{}", item.media_type)];
    if let (Some(source), Some(media_id)) = (item.source, item.media_id) {
        entities.push(format!("media:{source}:{media_id}"));
    }
    Some(EventInput {
        external_id: format!("history-{}-{}", item.media_type, item.instance_id),
        source: "cinetrack".into(),
        kind: item.media_type,
        title,
        start_ms,
        end_ms: Some(start_ms),
        url: format!(
            "{}{}",
            public_url.trim_end_matches('/'),
            if item.relative_url.starts_with('/') {
                item.relative_url
            } else {
                format!("/{}", item.relative_url)
            }
        ),
        color: Some("#f59e0b".into()),
        entities,
    })
}

pub async fn sync_cinetrack_once(
    store: &Store,
    api_url: &str,
    public_url: &str,
    api_key: &str,
) -> std::result::Result<usize, Box<dyn StdError + Send + Sync>> {
    let client = Client::builder()
        .timeout(Duration::from_secs(180))
        .build()?;
    let mut state = store
        .connector_cursor("cinetrack")?
        .and_then(|value| serde_json::from_str::<CinetrackSyncState>(&value).ok())
        .unwrap_or_default();
    let mut offset = cinetrack_initial_offset(state.backfill_complete, state.offset);
    let mut synced = 0_usize;
    loop {
        let page = client
            .get(format!("{}/api/v1/history/", api_url.trim_end_matches('/')))
            .header("X-API-Key", api_key)
            .query(&[
                ("limit", "200"),
                ("offset", &offset.to_string()),
                ("flat", "true"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json::<HistoryPage>()
            .await?;
        let count = page.results.len();
        let mut events = Vec::with_capacity(count);
        let mut reached_existing = false;
        for raw in page.results {
            let item = raw.item.unwrap_or(Value::Null);
            let entry_key = match raw.entry_key {
                Value::String(value) => value,
                other => other.to_string(),
            };
            let instance_id = match raw.instance_id {
                Value::String(value) => value,
                other => other.to_string(),
            };
            let history = CinetrackHistory {
                entry_key,
                instance_id,
                media_type: raw.media_type,
                title: raw.title,
                display_title: raw.display_title,
                played_at: raw.played_at_local,
                relative_url: raw.url,
                source: item
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                media_id: item.get("media_id").and_then(|value| {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| Some(value.to_string()))
                }),
            };
            if let Some(event) = cinetrack_history_to_event(history, public_url) {
                if store.event_exists("cinetrack", &event.external_id)? {
                    reached_existing = true;
                    if state.backfill_complete {
                        break;
                    }
                    continue;
                }
                events.push(event);
            }
        }
        synced += store.upsert_events(events)?;
        offset += count;
        if !state.backfill_complete {
            state.offset = offset;
            store.set_connector_cursor("cinetrack", &serde_json::to_string(&state)?)?;
        }
        if !cinetrack_page_should_continue(
            state.backfill_complete,
            reached_existing,
            offset,
            page.pagination.total,
        ) || count == 0
        {
            if !state.backfill_complete && offset >= page.pagination.total {
                store.delete_legacy_cinetrack_cache()?;
                state.backfill_complete = true;
                state.offset = 0;
                store.set_connector_cursor("cinetrack", &serde_json::to_string(&state)?)?;
            }
            break;
        }
    }
    Ok(synced)
}
