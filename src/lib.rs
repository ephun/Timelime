use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use chrono::Utc;
use rand::{Rng, distr::Alphanumeric};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use url::Url;
use uuid::Uuid;

mod cinetrack;
mod dawarich;
mod gmv;
mod immich;
mod msgvault;
mod web;
pub use cinetrack::{
    CinetrackHistory, cinetrack_history_to_event, cinetrack_initial_offset,
    cinetrack_page_should_continue, sync_cinetrack_once,
};
pub use dawarich::{DawarichVisit, dawarich_visit_to_event, sync_dawarich_once};
pub use gmv::{GmvPlay, gmv_page_should_continue, gmv_play_to_event, sync_gmv_once};
pub use immich::{ImmichAsset, immich_asset_to_event, sync_immich_once};
pub use msgvault::{MsgVaultMessage, msgvault_message_to_event, sync_msgvault_once};
pub use web::app;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("authentication failed")]
    Authentication,
    #[error("password error")]
    Password,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone)]
pub struct Store(Arc<Mutex<Connection>>);

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ConnectionConfig {
    pub kind: String,
    pub enabled: bool,
    pub api_url: String,
    pub public_url: String,
    pub secret_path: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EventInput {
    pub external_id: String,
    pub source: String,
    pub kind: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub url: String,
    pub color: Option<String>,
    #[serde(default)]
    pub entities: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Event {
    pub id: String,
    pub external_id: String,
    pub source: String,
    pub kind: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub url: String,
    pub color: String,
    pub entities: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Bucket {
    pub start_ms: i64,
    pub end_ms: i64,
    pub count: i64,
    pub source: String,
    pub color: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TimelineItem {
    Event(Event),
    Bucket(Bucket),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TimelinePage {
    pub from_ms: i64,
    pub to_ms: i64,
    pub total: i64,
    pub lod: bool,
    pub bucket_ms: Option<i64>,
    pub items: Vec<TimelineItem>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IssuedApiKey {
    pub id: String,
    pub name: String,
    pub secret: String,
}

fn hash_secret(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
fn random_secret(prefix: &str) -> String {
    let value: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(40)
        .map(char::from)
        .collect();
    format!("{prefix}{value}")
}
fn normalize_entity(value: &str) -> Result<String> {
    let (kind, name) = value
        .split_once(':')
        .ok_or_else(|| Error::Invalid("entity keys use kind:value".into()))?;
    let kind = kind.trim().to_lowercase();
    let name = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if kind.is_empty() || name.is_empty() {
        return Err(Error::Invalid("entity keys cannot be empty".into()));
    }
    Ok(format!("{kind}:{name}"))
}
fn nice_bucket(raw: i64) -> i64 {
    const STEPS: &[i64] = &[
        1_000,
        5_000,
        15_000,
        60_000,
        300_000,
        900_000,
        3_600_000,
        21_600_000,
        86_400_000,
        604_800_000,
        2_592_000_000,
        31_536_000_000,
    ];
    STEPS
        .iter()
        .copied()
        .find(|v| *v >= raw)
        .unwrap_or(raw.max(1))
}

fn safe_url(value: &str) -> bool {
    Url::parse(value)
        .ok()
        .is_some_and(|parsed| matches!(parsed.scheme(), "http" | "https"))
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }
    fn from_connection(connection: Connection) -> Result<Self> {
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;
            CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY, username TEXT UNIQUE NOT NULL, password_hash TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS sessions (secret_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, expires_ms INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS api_keys (id TEXT PRIMARY KEY, name TEXT NOT NULL, secret_hash TEXT UNIQUE NOT NULL, created_ms INTEGER NOT NULL, last_used_ms INTEGER);
            CREATE TABLE IF NOT EXISTS events (id TEXT PRIMARY KEY, external_id TEXT NOT NULL, source TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL, start_ms INTEGER NOT NULL, end_ms INTEGER, url TEXT NOT NULL, color TEXT NOT NULL, updated_ms INTEGER NOT NULL, UNIQUE(source, external_id));
            CREATE INDEX IF NOT EXISTS events_time ON events(start_ms, end_ms);
            CREATE INDEX IF NOT EXISTS events_source_time ON events(source, start_ms);
            CREATE TABLE IF NOT EXISTS connector_state (connector TEXT PRIMARY KEY, cursor TEXT NOT NULL, updated_ms INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS connections (kind TEXT PRIMARY KEY, enabled INTEGER NOT NULL, api_url TEXT NOT NULL, public_url TEXT NOT NULL, secret_path TEXT, updated_ms INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS entities (id INTEGER PRIMARY KEY, entity_key TEXT UNIQUE NOT NULL);
            CREATE TABLE IF NOT EXISTS event_entities (event_id TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE, entity_id INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE, PRIMARY KEY(event_id, entity_id));")?;
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    pub fn needs_setup(&self) -> Result<bool> {
        let db = self.0.lock().unwrap();
        Ok(db.query_row("SELECT COUNT(*) = 0 FROM users", [], |r| r.get(0))?)
    }
    pub fn create_owner(&self, username: &str, password: &str) -> Result<()> {
        if username.trim().len() < 3 || password.len() < 12 {
            return Err(Error::Invalid(
                "username must be 3+ characters and password 12+ characters".into(),
            ));
        }
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
        if count != 0 {
            return Err(Error::Invalid("setup is already complete".into()));
        }
        let mut salt_bytes = [0_u8; 16];
        rand::rng().fill(&mut salt_bytes);
        let salt = SaltString::encode_b64(&salt_bytes).map_err(|_| Error::Password)?;
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|_| Error::Password)?
            .to_string();
        tx.execute(
            "INSERT INTO users(username,password_hash) VALUES(?1,?2)",
            params![username.trim(), hash],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn login(&self, username: &str, password: &str) -> Result<String> {
        let db = self.0.lock().unwrap();
        let row: Option<(i64, String)> = db
            .query_row(
                "SELECT id,password_hash FROM users WHERE username=?1",
                [username],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (id, hash) = row.ok_or(Error::Authentication)?;
        let parsed = PasswordHash::new(&hash).map_err(|_| Error::Password)?;
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .map_err(|_| Error::Authentication)?;
        let secret = random_secret("tls_");
        let expires = Utc::now().timestamp_millis() + 30 * 86_400_000;
        db.execute(
            "INSERT INTO sessions(secret_hash,user_id,expires_ms) VALUES(?1,?2,?3)",
            params![hash_secret(&secret), id, expires],
        )?;
        Ok(secret)
    }
    pub fn session_user(&self, session: &str, now_ms: i64) -> Result<Option<String>> {
        let db = self.0.lock().unwrap();
        Ok(db.query_row("SELECT u.username FROM sessions s JOIN users u ON u.id=s.user_id WHERE s.secret_hash=?1 AND s.expires_ms>?2", params![hash_secret(session), now_ms], |r| r.get(0)).optional()?)
    }
    pub fn logout(&self, session: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "DELETE FROM sessions WHERE secret_hash=?1",
            [hash_secret(session)],
        )?;
        Ok(())
    }
    pub fn issue_api_key(&self, name: &str) -> Result<IssuedApiKey> {
        if name.trim().is_empty() {
            return Err(Error::Invalid("key name is required".into()));
        }
        let issued = IssuedApiKey {
            id: Uuid::new_v4().to_string(),
            name: name.trim().into(),
            secret: random_secret("tlm_"),
        };
        self.0.lock().unwrap().execute(
            "INSERT INTO api_keys(id,name,secret_hash,created_ms) VALUES(?1,?2,?3,?4)",
            params![
                issued.id,
                issued.name,
                hash_secret(&issued.secret),
                Utc::now().timestamp_millis()
            ],
        )?;
        Ok(issued)
    }
    pub fn authenticate_api_key(&self, secret: &str) -> Result<bool> {
        let hash = hash_secret(secret);
        let db = self.0.lock().unwrap();
        let found: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM api_keys WHERE secret_hash=?1)",
            [&hash],
            |r| r.get(0),
        )?;
        if found {
            db.execute(
                "UPDATE api_keys SET last_used_ms=?1 WHERE secret_hash=?2",
                params![Utc::now().timestamp_millis(), hash],
            )?;
        }
        Ok(found)
    }
    pub fn database_contains(&self, value: &str) -> Result<bool> {
        let db = self.0.lock().unwrap();
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM api_keys WHERE id=?1 OR name=?1 OR secret_hash=?1)",
            [value],
            |r| r.get(0),
        )?)
    }
    pub fn connection(&self, kind: &str) -> Result<Option<ConnectionConfig>> {
        let connection = self.0.lock().expect("database lock");
        Ok(connection
            .query_row(
                "SELECT kind,enabled,api_url,public_url,secret_path FROM connections WHERE kind=?1",
                params![kind],
                |row| {
                    Ok(ConnectionConfig {
                        kind: row.get(0)?,
                        enabled: row.get(1)?,
                        api_url: row.get(2)?,
                        public_url: row.get(3)?,
                        secret_path: row.get(4)?,
                    })
                },
            )
            .optional()?)
    }
    pub fn connections(&self) -> Result<Vec<ConnectionConfig>> {
        let connection = self.0.lock().expect("database lock");
        let mut statement = connection.prepare(
            "SELECT kind,enabled,api_url,public_url,secret_path FROM connections ORDER BY kind",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(ConnectionConfig {
                kind: row.get(0)?,
                enabled: row.get(1)?,
                api_url: row.get(2)?,
                public_url: row.get(3)?,
                secret_path: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
    pub fn upsert_connection(&self, input: ConnectionConfig) -> Result<()> {
        if input.kind.trim().is_empty() || !safe_url(&input.api_url) || !safe_url(&input.public_url)
        {
            return Err(Error::Invalid("invalid connection configuration".into()));
        }
        let connection = self.0.lock().expect("database lock");
        connection.execute(
            "INSERT INTO connections(kind,enabled,api_url,public_url,secret_path,updated_ms)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(kind) DO UPDATE SET enabled=excluded.enabled,api_url=excluded.api_url,public_url=excluded.public_url,secret_path=excluded.secret_path,updated_ms=excluded.updated_ms",
            params![input.kind, input.enabled, input.api_url, input.public_url, input.secret_path, Utc::now().timestamp_millis()],
        )?;
        Ok(())
    }
    pub fn connector_cursor(&self, connector: &str) -> Result<Option<String>> {
        let connection = self.0.lock().expect("database lock");
        Ok(connection
            .query_row(
                "SELECT cursor FROM connector_state WHERE connector=?1",
                params![connector],
                |row| row.get(0),
            )
            .optional()?)
    }
    pub fn set_connector_cursor(&self, connector: &str, cursor: &str) -> Result<()> {
        let connection = self.0.lock().expect("database lock");
        connection.execute(
            "INSERT INTO connector_state(connector,cursor,updated_ms) VALUES(?1,?2,?3)
             ON CONFLICT(connector) DO UPDATE SET cursor=excluded.cursor, updated_ms=excluded.updated_ms",
            params![connector, cursor, Utc::now().timestamp_millis()],
        )?;
        Ok(())
    }
    pub fn delete_legacy_cinetrack_cache(&self) -> Result<usize> {
        let connection = self.0.lock().expect("database lock");
        Ok(connection.execute(
            "DELETE FROM events WHERE source='cinetrack' AND external_id GLOB 'history-[0-9]*'",
            [],
        )?)
    }
    pub fn event_exists(&self, source: &str, external_id: &str) -> Result<bool> {
        let connection = self.0.lock().expect("database lock");
        Ok(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM events WHERE source=?1 AND external_id=?2)",
            params![source, external_id],
            |row| row.get(0),
        )?)
    }
    pub fn upsert_event(&self, input: EventInput) -> Result<String> {
        if input.external_id.trim().is_empty()
            || input.source.trim().is_empty()
            || input.title.trim().is_empty()
        {
            return Err(Error::Invalid(
                "external_id, source, and title are required".into(),
            ));
        }
        let parsed = Url::parse(&input.url).map_err(|_| Error::Invalid("url is invalid".into()))?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err(Error::Invalid("url must use http or https".into()));
        }
        if input.end_ms.is_some_and(|end| end < input.start_ms) {
            return Err(Error::Invalid("end_ms cannot precede start_ms".into()));
        }
        let entities = input
            .entities
            .iter()
            .map(|e| normalize_entity(e))
            .collect::<Result<Vec<_>>>()?;
        let color = input.color.unwrap_or_else(|| "#7c8cff".into());
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM events WHERE source=?1 AND external_id=?2",
                params![input.source, input.external_id],
                |r| r.get(0),
            )
            .optional()?;
        let id = existing.unwrap_or_else(|| Uuid::new_v4().to_string());
        tx.execute("INSERT INTO events(id,external_id,source,kind,title,start_ms,end_ms,url,color,updated_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(source,external_id) DO UPDATE SET kind=excluded.kind,title=excluded.title,start_ms=excluded.start_ms,end_ms=excluded.end_ms,url=excluded.url,color=excluded.color,updated_ms=excluded.updated_ms", params![id,input.external_id,input.source,input.kind,input.title,input.start_ms,input.end_ms,input.url,color,Utc::now().timestamp_millis()])?;
        tx.execute("DELETE FROM event_entities WHERE event_id=?1", [&id])?;
        for entity in entities {
            tx.execute(
                "INSERT INTO entities(entity_key) VALUES(?1) ON CONFLICT(entity_key) DO NOTHING",
                [&entity],
            )?;
            let entity_id: i64 = tx.query_row(
                "SELECT id FROM entities WHERE entity_key=?1",
                [&entity],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO event_entities(event_id,entity_id) VALUES(?1,?2)",
                params![id, entity_id],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
    pub fn upsert_events(&self, inputs: Vec<EventInput>) -> Result<usize> {
        let count = inputs.len();
        let mut prepared = Vec::with_capacity(count);
        for input in inputs {
            if input.external_id.trim().is_empty()
                || input.source.trim().is_empty()
                || input.title.trim().is_empty()
            {
                return Err(Error::Invalid(
                    "external_id, source, and title are required".into(),
                ));
            }
            let parsed =
                Url::parse(&input.url).map_err(|_| Error::Invalid("url is invalid".into()))?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err(Error::Invalid("url must use http or https".into()));
            }
            if input.end_ms.is_some_and(|end| end < input.start_ms) {
                return Err(Error::Invalid("end_ms cannot precede start_ms".into()));
            }
            let entities = input
                .entities
                .iter()
                .map(|entity| normalize_entity(entity))
                .collect::<Result<Vec<_>>>()?;
            prepared.push((input, entities));
        }
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        for (input, entities) in prepared {
            let id = tx
                .query_row(
                    "SELECT id FROM events WHERE source=?1 AND external_id=?2",
                    params![input.source, input.external_id],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let color = input.color.unwrap_or_else(|| "#7c8cff".into());
            tx.execute("INSERT INTO events(id,external_id,source,kind,title,start_ms,end_ms,url,color,updated_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(source,external_id) DO UPDATE SET kind=excluded.kind,title=excluded.title,start_ms=excluded.start_ms,end_ms=excluded.end_ms,url=excluded.url,color=excluded.color,updated_ms=excluded.updated_ms", params![id,input.external_id,input.source,input.kind,input.title,input.start_ms,input.end_ms,input.url,color,Utc::now().timestamp_millis()])?;
            tx.execute("DELETE FROM event_entities WHERE event_id=?1", [&id])?;
            for entity in entities {
                tx.execute(
                    "INSERT INTO entities(entity_key) VALUES(?1) ON CONFLICT(entity_key) DO NOTHING",
                    [&entity],
                )?;
                let entity_id: i64 = tx.query_row(
                    "SELECT id FROM entities WHERE entity_key=?1",
                    [&entity],
                    |row| row.get(0),
                )?;
                tx.execute(
                    "INSERT INTO event_entities(event_id,entity_id) VALUES(?1,?2)",
                    params![id, entity_id],
                )?;
            }
        }
        tx.commit()?;
        Ok(count)
    }
    pub fn timeline(&self, from_ms: i64, to_ms: i64, pixels: usize) -> Result<TimelinePage> {
        if to_ms <= from_ms || pixels == 0 {
            return Err(Error::Invalid("invalid timeline range".into()));
        }
        let db = self.0.lock().unwrap();
        let total: i64 = db.query_row(
            "SELECT COUNT(*) FROM events WHERE start_ms<=?2 AND COALESCE(end_ms,start_ms)>=?1",
            params![from_ms, to_ms],
            |r| r.get(0),
        )?;
        let dense = total > (pixels as i64 * 2);
        if dense {
            let bucket_ms = nice_bucket(((to_ms - from_ms) / pixels as i64).max(1));
            let mut stmt = db.prepare("SELECT ((start_ms-?1)/?3)*?3+?1 bucket, COUNT(*), MIN(source), MIN(color) FROM events WHERE start_ms>=?1 AND start_ms<=?2 GROUP BY bucket ORDER BY bucket LIMIT ?4")?;
            let rows = stmt.query_map(
                params![from_ms, to_ms, bucket_ms, (pixels * 2) as i64],
                |r| {
                    Ok(TimelineItem::Bucket(Bucket {
                        start_ms: r.get(0)?,
                        end_ms: r.get::<_, i64>(0)? + bucket_ms,
                        count: r.get(1)?,
                        source: r.get(2)?,
                        color: r.get(3)?,
                    }))
                },
            )?;
            return Ok(TimelinePage {
                from_ms,
                to_ms,
                total,
                lod: true,
                bucket_ms: Some(bucket_ms),
                items: rows.collect::<std::result::Result<Vec<_>, _>>()?,
            });
        }
        let mut stmt = db.prepare("SELECT e.id,e.external_id,e.source,e.kind,e.title,e.start_ms,e.end_ms,e.url,e.color,COALESCE(GROUP_CONCAT(en.entity_key, char(31)),'') FROM events e LEFT JOIN event_entities ee ON ee.event_id=e.id LEFT JOIN entities en ON en.id=ee.entity_id WHERE e.start_ms<=?2 AND COALESCE(e.end_ms,e.start_ms)>=?1 GROUP BY e.id ORDER BY e.start_ms LIMIT ?3")?;
        let rows = stmt.query_map(params![from_ms, to_ms, (pixels * 2) as i64], |r| {
            let joined: String = r.get(9)?;
            Ok(TimelineItem::Event(Event {
                id: r.get(0)?,
                external_id: r.get(1)?,
                source: r.get(2)?,
                kind: r.get(3)?,
                title: r.get(4)?,
                start_ms: r.get(5)?,
                end_ms: r.get(6)?,
                url: r.get(7)?,
                color: r.get(8)?,
                entities: if joined.is_empty() {
                    vec![]
                } else {
                    joined.split('\u{1f}').map(str::to_owned).collect()
                },
            }))
        })?;
        Ok(TimelinePage {
            from_ms,
            to_ms,
            total,
            lod: false,
            bucket_ms: None,
            items: rows.collect::<std::result::Result<Vec<_>, _>>()?,
        })
    }
}
