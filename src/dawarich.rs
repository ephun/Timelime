use crate::{EventInput, Store};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::Deserialize;
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug)]
pub struct DawarichVisit {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub started_at: String,
    pub ended_at: String,
    pub place_name: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
}

#[derive(Deserialize)]
struct RawVisit {
    id: i64,
    name: String,
    status: String,
    started_at: String,
    ended_at: String,
    place: Option<RawPlace>,
}

#[derive(Deserialize)]
struct RawPlace {
    name: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

pub fn dawarich_visit_to_event(visit: DawarichVisit, public_url: &str) -> Option<EventInput> {
    if visit.status.eq_ignore_ascii_case("declined") {
        return None;
    }
    let start_ms = DateTime::parse_from_rfc3339(&visit.started_at)
        .ok()?
        .timestamp_millis();
    let end_ms = DateTime::parse_from_rfc3339(&visit.ended_at)
        .ok()?
        .timestamp_millis();
    if end_ms < start_ms {
        return None;
    }
    let place = visit
        .place_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| visit.name.clone());
    let mut entities = vec![format!("place:{place}")];
    if let Some(city) = visit.city.filter(|name| !name.trim().is_empty()) {
        entities.push(format!("city:{city}"));
    }
    if let Some(country) = visit.country.filter(|name| !name.trim().is_empty()) {
        entities.push(format!("country:{country}"));
    }
    let date = DateTime::parse_from_rfc3339(&visit.started_at)
        .ok()?
        .date_naive();
    Some(EventInput {
        external_id: format!("visit-{}", visit.id),
        source: "dawarich".into(),
        kind: "place".into(),
        title: place,
        start_ms,
        end_ms: Some(end_ms),
        url: format!(
            "{}/?panel=timeline&date={date}&visit_id={}",
            public_url.trim_end_matches('/'),
            visit.id
        ),
        color: Some("#38bdf8".into()),
        entities,
    })
}

pub async fn sync_dawarich_once(
    store: &Store,
    api_url: &str,
    public_url: &str,
    api_key: &str,
) -> std::result::Result<usize, Box<dyn StdError + Send + Sync>> {
    let client = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let end_at = Utc::now().to_rfc3339();
    let mut page = 1_u64;
    let mut synced = 0_usize;
    loop {
        let response = client
            .get(format!("{}/api/v1/visits", api_url.trim_end_matches('/')))
            .bearer_auth(api_key)
            .query(&[
                ("start_at", "1970-01-01T00:00:00Z".to_owned()),
                ("end_at", end_at.clone()),
                ("page", page.to_string()),
                ("per_page", "500".to_owned()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json::<Vec<RawVisit>>()
            .await?;
        let count = response.len();
        for raw in response {
            let place = raw.place;
            let visit = DawarichVisit {
                id: raw.id,
                name: raw.name,
                status: raw.status,
                started_at: raw.started_at,
                ended_at: raw.ended_at,
                place_name: place.as_ref().and_then(|value| value.name.clone()),
                city: place.as_ref().and_then(|value| value.city.clone()),
                country: place.and_then(|value| value.country),
            };
            if let Some(event) = dawarich_visit_to_event(visit, public_url) {
                store.upsert_event(event)?;
                synced += 1;
            }
        }
        if count < 500 {
            break;
        }
        page += 1;
    }
    Ok(synced)
}
