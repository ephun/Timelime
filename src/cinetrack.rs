use crate::{EventInput, Store};
use chrono::DateTime;
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug)]
pub struct CinetrackHistory {
    pub entry_key: String,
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
    media_type: String,
    title: String,
    display_title: String,
    played_at_local: String,
    url: String,
    item: Option<Value>,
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
        external_id: format!("history-{}", item.entry_key),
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
    let client = Client::builder().timeout(Duration::from_secs(60)).build()?;
    let mut offset = 0_usize;
    let mut synced = 0_usize;
    loop {
        let page = client
            .get(format!("{}/api/v1/history/", api_url.trim_end_matches('/')))
            .header("X-API-Key", api_key)
            .query(&[
                ("limit", "100"),
                ("offset", &offset.to_string()),
                ("flat", "true"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json::<HistoryPage>()
            .await?;
        let count = page.results.len();
        for raw in page.results {
            let item = raw.item.unwrap_or(Value::Null);
            let entry_key = match raw.entry_key {
                Value::String(value) => value,
                other => other.to_string(),
            };
            let history = CinetrackHistory {
                entry_key,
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
                store.upsert_event(event)?;
                synced += 1;
            }
        }
        offset += count;
        if count == 0 || offset >= page.pagination.total {
            break;
        }
    }
    Ok(synced)
}
