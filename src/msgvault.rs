use crate::{EventInput, Store};
use chrono::DateTime;
use reqwest::Client;
use serde::Deserialize;
use std::{error::Error as StdError, time::Duration};

#[derive(Clone, Debug, Deserialize)]
pub struct MsgVaultMessage {
    pub id: i64,
    pub source_id: i64,
    pub conversation_id: i64,
    pub message_type: Option<String>,
    pub sent_at: Option<String>,
    pub received_at: Option<String>,
    pub internal_date: Option<String>,
    pub subject: Option<String>,
    pub snippet: Option<String>,
    pub deleted_at: Option<String>,
}

#[derive(Deserialize)]
struct ChangesResponse {
    messages: Vec<MsgVaultMessage>,
    has_more: bool,
    next_cursor: String,
}

pub fn msgvault_message_to_event(message: MsgVaultMessage, public_url: &str) -> Option<EventInput> {
    if message.deleted_at.is_some() {
        return None;
    }
    let timestamp = message
        .sent_at
        .as_deref()
        .or(message.received_at.as_deref())
        .or(message.internal_date.as_deref())?;
    let start_ms = DateTime::parse_from_rfc3339(timestamp)
        .ok()?
        .timestamp_millis();
    let title = message
        .subject
        .filter(|value| !value.trim().is_empty())
        .or_else(|| message.snippet.filter(|value| !value.trim().is_empty()))
        .or(message.message_type)
        .unwrap_or_else(|| "Message".into());
    Some(EventInput {
        external_id: format!("message-{}", message.id),
        source: "msgvault".into(),
        kind: "message".into(),
        title,
        start_ms,
        end_ms: Some(start_ms),
        url: format!(
            "{}/messages/{}",
            public_url.trim_end_matches('/'),
            message.id
        ),
        color: Some("#a78bfa".into()),
        entities: vec![
            format!("conversation:{}", message.conversation_id),
            format!("msgvault-source:{}", message.source_id),
        ],
    })
}

pub async fn sync_msgvault_once(
    store: &Store,
    api_url: &str,
    public_url: &str,
    api_key: &str,
) -> std::result::Result<usize, Box<dyn StdError + Send + Sync>> {
    let client = Client::builder().timeout(Duration::from_secs(60)).build()?;
    let mut cursor = store.connector_cursor("msgvault")?;
    let mut synced = 0_usize;
    loop {
        let mut request = client
            .get(format!(
                "{}/api/v1/messages/changes",
                api_url.trim_end_matches('/')
            ))
            .header("X-Api-Key", api_key)
            .query(&[("limit", "500")]);
        if let Some(value) = cursor.as_deref() {
            request = request.query(&[("cursor", value)]);
        }
        let page = request
            .send()
            .await?
            .error_for_status()?
            .json::<ChangesResponse>()
            .await?;
        for message in page.messages {
            if let Some(event) = msgvault_message_to_event(message, public_url) {
                store.upsert_event(event)?;
                synced += 1;
            }
        }
        store.set_connector_cursor("msgvault", &page.next_cursor)?;
        cursor = Some(page.next_cursor);
        if !page.has_more {
            break;
        }
    }
    Ok(synced)
}
