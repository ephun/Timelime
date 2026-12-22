use crate::{EventInput, Store};
use chrono::DateTime;
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug)]
pub struct ImmichAsset {
    pub id: String,
    pub asset_type: String,
    pub original_file_name: String,
    pub file_created_at: String,
    pub people: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAsset {
    id: String,
    #[serde(rename = "type")]
    asset_type: String,
    original_file_name: String,
    file_created_at: String,
    #[serde(default)]
    people: Vec<RawPerson>,
}

#[derive(Deserialize)]
struct RawPerson {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct SearchResponse {
    assets: SearchAssets,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchAssets {
    items: Vec<RawAsset>,
    next_page: Option<Value>,
}

pub fn immich_asset_to_event(asset: ImmichAsset, public_url: &str) -> crate::Result<EventInput> {
    let start_ms = DateTime::parse_from_rfc3339(&asset.file_created_at)
        .map_err(|_| crate::Error::Invalid("Immich asset timestamp is invalid".into()))?
        .timestamp_millis();
    let kind = if asset.asset_type.eq_ignore_ascii_case("VIDEO") {
        "video"
    } else {
        "photo"
    };
    Ok(EventInput {
        external_id: asset.id.clone(),
        source: "immich".into(),
        kind: kind.into(),
        title: asset.original_file_name,
        start_ms,
        end_ms: None,
        url: format!("{}/photos/{}", public_url.trim_end_matches('/'), asset.id),
        color: Some(
            if kind == "video" {
                "#f59e0b"
            } else {
                "#a78bfa"
            }
            .into(),
        ),
        entities: asset
            .people
            .into_iter()
            .filter(|name| !name.trim().is_empty())
            .map(|name| format!("person:{name}"))
            .collect(),
    })
}

pub async fn sync_immich_once(
    store: &Store,
    api_url: &str,
    public_url: &str,
    api_key: &str,
) -> std::result::Result<usize, Box<dyn StdError + Send + Sync>> {
    let client = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let mut page = 1_u64;
    let mut synced = 0_usize;
    loop {
        let response = client
            .post(format!(
                "{}/api/search/metadata",
                api_url.trim_end_matches('/')
            ))
            .header("x-api-key", api_key)
            .json(&json!({"page": page, "size": 1000, "withDeleted": false}))
            .send()
            .await?
            .error_for_status()?
            .json::<SearchResponse>()
            .await?;
        let has_next = response.assets.next_page.is_some();
        let count = response.assets.items.len();
        for raw in response.assets.items {
            let asset = ImmichAsset {
                id: raw.id,
                asset_type: raw.asset_type,
                original_file_name: raw.original_file_name,
                file_created_at: raw.file_created_at,
                people: raw.people.into_iter().map(|person| person.name).collect(),
            };
            store.upsert_event(immich_asset_to_event(asset, public_url)?)?;
            synced += 1;
        }
        if count == 0 || !has_next {
            break;
        }
        page += 1;
    }
    Ok(synced)
}
