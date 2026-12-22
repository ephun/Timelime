use crate::{EventInput, Store};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug, Deserialize)]
pub struct GmvPlay {
    pub id: String,
    pub time: i64,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub artist_key: Option<String>,
    pub album_key: Option<String>,
}

#[derive(Deserialize)]
struct MusicPage {
    rows: Vec<GmvPlay>,
    has_more: bool,
    next_cursor: Option<MusicCursor>,
}

#[derive(Clone, Deserialize, Serialize)]
struct MusicCursor {
    time: i64,
    id: String,
}

#[derive(Default, Deserialize, Serialize)]
struct GmvSyncState {
    backfill_complete: bool,
    cursor: Option<MusicCursor>,
}

pub fn gmv_page_should_continue(
    backfill_complete: bool,
    has_more: bool,
    reached_existing: bool,
) -> bool {
    has_more && !(backfill_complete && reached_existing)
}

pub fn gmv_play_to_event(play: GmvPlay, public_url: &str) -> Option<EventInput> {
    if play.id.trim().is_empty() || play.artist.trim().is_empty() || play.title.trim().is_empty() {
        return None;
    }
    let start_ms = if play.time.abs() < 10_000_000_000 {
        play.time.checked_mul(1000)?
    } else {
        play.time
    };
    let mut entities = Vec::new();
    if let Some(key) = play.artist_key.filter(|value| !value.is_empty()) {
        entities.push(key);
    } else {
        entities.push(format!("artist:{}", play.artist));
    }
    if let Some(key) = play.album_key.filter(|value| !value.is_empty()) {
        entities.push(key);
    } else if !play.album.trim().is_empty() {
        entities.push(format!("album:{}:{}", play.artist, play.album));
    }
    Some(EventInput {
        external_id: play.id,
        source: "grafanamusicvis".into(),
        kind: "listen".into(),
        title: format!("{} — {}", play.artist, play.title),
        start_ms,
        end_ms: Some(start_ms),
        url: format!("{}/a/ephun-music-app", public_url.trim_end_matches('/')),
        color: Some("#22c55e".into()),
        entities,
    })
}

pub async fn sync_gmv_once(
    store: &Store,
    api_url: &str,
    public_url: &str,
) -> std::result::Result<usize, Box<dyn StdError + Send + Sync>> {
    let client = Client::builder().timeout(Duration::from_secs(60)).build()?;
    let mut state = store
        .connector_cursor("grafanamusicvis")?
        .and_then(|value| serde_json::from_str::<GmvSyncState>(&value).ok())
        .unwrap_or_default();
    let mut cursor = state.cursor.clone();
    let mut synced = 0_usize;
    loop {
        let mut request = client
            .get(format!(
                "{}/api/datasources/uid/music/resources/music",
                api_url.trim_end_matches('/')
            ))
            .query(&[("limit", "100")]);
        if let Some(value) = cursor.as_ref() {
            request = request.query(&[
                ("before_time", value.time.to_string()),
                ("before_id", value.id.clone()),
            ]);
        }
        let page = request
            .send()
            .await?
            .error_for_status()?
            .json::<MusicPage>()
            .await?;
        let mut reached_existing = false;
        let mut events = Vec::with_capacity(page.rows.len());
        for play in page.rows {
            if store.event_exists("grafanamusicvis", &play.id)? {
                reached_existing = true;
                if state.backfill_complete {
                    break;
                }
                continue;
            }
            if let Some(event) = gmv_play_to_event(play, public_url) {
                events.push(event);
            }
        }
        synced += store.upsert_events(events)?;
        cursor = page.next_cursor;
        if !gmv_page_should_continue(state.backfill_complete, page.has_more, reached_existing)
            || cursor.is_none()
        {
            if !state.backfill_complete && (!page.has_more || cursor.is_none()) {
                state.backfill_complete = true;
                state.cursor = None;
                store.set_connector_cursor("grafanamusicvis", &serde_json::to_string(&state)?)?;
            }
            break;
        }
        if !state.backfill_complete {
            state.cursor = cursor.clone();
            store.set_connector_cursor("grafanamusicvis", &serde_json::to_string(&state)?)?;
        }
    }
    Ok(synced)
}
