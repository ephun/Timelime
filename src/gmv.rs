use crate::{EventInput, Store};
use reqwest::Client;
use serde::Deserialize;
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

#[derive(Deserialize)]
struct MusicCursor {
    time: i64,
    id: String,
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
    let mut cursor: Option<MusicCursor> = None;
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
        for play in page.rows {
            if store.event_exists("grafanamusicvis", &play.id)? {
                reached_existing = true;
                break;
            }
            if let Some(event) = gmv_play_to_event(play, public_url) {
                store.upsert_event(event)?;
                synced += 1;
            }
        }
        cursor = page.next_cursor;
        if reached_existing || !page.has_more || cursor.is_none() {
            break;
        }
    }
    Ok(synced)
}
