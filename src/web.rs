use crate::{ConnectionConfig, Error, EventInput, Store};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}
#[derive(Deserialize)]
struct KeyRequest {
    name: String,
}
#[derive(Deserialize)]
struct TimelineQuery {
    from_ms: i64,
    to_ms: i64,
    pixels: usize,
}
#[derive(Deserialize)]
struct ConnectionUpdate {
    enabled: bool,
    api_url: String,
    public_url: String,
    api_key: Option<String>,
}
#[derive(Serialize)]
struct ConnectionView {
    kind: &'static str,
    title: &'static str,
    family: &'static str,
    enabled: bool,
    api_url: String,
    public_url: String,
    has_secret: bool,
}
#[derive(Serialize)]
struct ConnectionTest {
    ok: bool,
    detail: String,
}
#[derive(Serialize)]
struct ApiError {
    error: String,
}

fn failure(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ApiError {
            error: message.into(),
        }),
    )
        .into_response()
}
fn map_error(error: Error) -> Response {
    match error {
        Error::Authentication => failure(StatusCode::UNAUTHORIZED, error.to_string()),
        Error::Invalid(_) => failure(StatusCode::BAD_REQUEST, error.to_string()),
        _ => failure(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
    }
}
fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            (key == "timelime_session").then_some(value)
        })
}
fn require_session(store: &Store, headers: &HeaderMap) -> std::result::Result<String, Response> {
    let secret = cookie(headers)
        .ok_or_else(|| failure(StatusCode::UNAUTHORIZED, "authentication required"))?;
    store
        .session_user(secret, Utc::now().timestamp_millis())
        .map_err(map_error)?
        .ok_or_else(|| failure(StatusCode::UNAUTHORIZED, "authentication required"))
}
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

async fn journal_page() -> Html<&'static str> {
    Html(include_str!("../static/journal.html"))
}
async fn index() -> Html<&'static str> {
    Html(include_str!("../static/index.html"))
}
async fn css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../static/app.css"),
    )
}
async fn js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../static/app.js"),
    )
}
async fn timeline_state_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../static/timeline-state.mjs"),
    )
}
async fn status(State(store): State<Store>) -> Response {
    match store.needs_setup() {
        Ok(needs_setup) => {
            Json(json!({"needs_setup": needs_setup, "version": env!("CARGO_PKG_VERSION")}))
                .into_response()
        }
        Err(e) => map_error(e),
    }
}
async fn setup(State(store): State<Store>, Json(input): Json<Credentials>) -> Response {
    match store.create_owner(&input.username, &input.password) {
        Ok(()) => (StatusCode::CREATED, Json(json!({"created": true}))).into_response(),
        Err(e) => map_error(e),
    }
}
async fn login(State(store): State<Store>, Json(input): Json<Credentials>) -> Response {
    match store.login(&input.username, &input.password) {
        Ok(secret) => (
            StatusCode::NO_CONTENT,
            [(
                header::SET_COOKIE,
                format!(
                    "timelime_session={secret}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000"
                ),
            )],
        )
            .into_response(),
        Err(e) => map_error(e),
    }
}
async fn logout(State(store): State<Store>, headers: HeaderMap) -> Response {
    if let Some(secret) = cookie(&headers) {
        let _ = store.logout(secret);
    }
    (
        StatusCode::NO_CONTENT,
        [(
            header::SET_COOKIE,
            "timelime_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0",
        )],
    )
        .into_response()
}
async fn me(State(store): State<Store>, headers: HeaderMap) -> Response {
    match require_session(&store, &headers) {
        Ok(username) => Json(json!({"username":username})).into_response(),
        Err(response) => response,
    }
}
async fn issue_key(
    State(store): State<Store>,
    headers: HeaderMap,
    Json(input): Json<KeyRequest>,
) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    match store.issue_api_key(&input.name) {
        Ok(key) => (StatusCode::CREATED, Json(key)).into_response(),
        Err(e) => map_error(e),
    }
}
async fn ingest(
    State(store): State<Store>,
    headers: HeaderMap,
    Json(input): Json<EventInput>,
) -> Response {
    let Some(secret) = bearer(&headers) else {
        return failure(StatusCode::UNAUTHORIZED, "API key required");
    };
    match store.authenticate_api_key(secret) {
        Ok(true) => match store.upsert_event(input) {
            Ok(id) => (StatusCode::CREATED, Json(json!({"id":id}))).into_response(),
            Err(e) => map_error(e),
        },
        Ok(false) | Err(Error::Authentication) => {
            failure(StatusCode::UNAUTHORIZED, "invalid API key")
        }
        Err(e) => map_error(e),
    }
}
async fn thumbnail(
    State(store): State<Store>,
    headers: HeaderMap,
    Path(asset_id): Path<String>,
) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    if asset_id.len() > 64
        || !asset_id
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '-')
    {
        return failure(StatusCode::BAD_REQUEST, "invalid asset id");
    }
    let Ok(api_url) = std::env::var("TIMELIME_IMMICH_URL") else {
        return failure(StatusCode::NOT_FOUND, "Immich is not configured");
    };
    let Ok(key_file) = std::env::var("TIMELIME_IMMICH_API_KEY_FILE") else {
        return failure(StatusCode::NOT_FOUND, "Immich is not configured");
    };
    let Ok(api_key) = std::fs::read_to_string(key_file) else {
        return failure(StatusCode::BAD_GATEWAY, "Immich credential is unavailable");
    };
    let response = match reqwest::Client::new()
        .get(format!(
            "{}/api/assets/{asset_id}/thumbnail?size=thumbnail",
            api_url.trim_end_matches('/')
        ))
        .header("x-api-key", api_key.trim())
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return failure(StatusCode::BAD_GATEWAY, "Immich is unavailable"),
    };
    if !response.status().is_success() {
        return failure(StatusCode::BAD_GATEWAY, "Immich thumbnail is unavailable");
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/webp")
        .to_owned();
    let Ok(bytes) = response.bytes().await else {
        return failure(StatusCode::BAD_GATEWAY, "Immich thumbnail is unavailable");
    };
    let mut output = Response::new(Body::from(bytes));
    *output.status_mut() = StatusCode::OK;
    if let Ok(value) = HeaderValue::from_str(&content_type) {
        output.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    output.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    output
}

const CONNECTIONS: [(&str, &str, &str); 5] = [
    ("immich", "Immich", "Photos and video"),
    ("dawarich", "Dawarich", "Places and visits"),
    ("msgvault", "MsgVault", "Messages"),
    ("cinetrack", "Cinetrack", "Yamtrack-style media"),
    (
        "grafanamusicvis",
        "GrafanaMusicVis",
        "Koito-style listening",
    ),
];

fn connection_meta(kind: &str) -> Option<(&'static str, &'static str)> {
    CONNECTIONS
        .iter()
        .find(|(value, _, _)| *value == kind)
        .map(|(_, title, family)| (*title, *family))
}

async fn list_connections(State(store): State<Store>, headers: HeaderMap) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    let configured = match store.connections() {
        Ok(value) => value,
        Err(error) => return map_error(error),
    };
    let views = CONNECTIONS
        .iter()
        .map(|(kind, title, family)| {
            let current = configured.iter().find(|value| value.kind == *kind);
            ConnectionView {
                kind,
                title,
                family,
                enabled: current.is_some_and(|value| value.enabled),
                api_url: current.map_or_else(String::new, |value| value.api_url.clone()),
                public_url: current.map_or_else(String::new, |value| value.public_url.clone()),
                has_secret: current
                    .and_then(|value| value.secret_path.as_ref())
                    .is_some(),
            }
        })
        .collect::<Vec<_>>();
    Json(views).into_response()
}

async fn update_connection(
    State(store): State<Store>,
    headers: HeaderMap,
    Path(kind): Path<String>,
    Json(input): Json<ConnectionUpdate>,
) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    if connection_meta(&kind).is_none() {
        return failure(StatusCode::NOT_FOUND, "unsupported connection type");
    }
    let existing = match store.connection(&kind) {
        Ok(value) => value,
        Err(error) => return map_error(error),
    };
    let mut secret_path = existing.and_then(|value| value.secret_path);
    if let Some(secret) = input.api_key.filter(|value| !value.trim().is_empty()) {
        let root =
            std::env::var("TIMELIME_CONNECTION_DIR").unwrap_or_else(|_| "/data/connections".into());
        if std::fs::create_dir_all(&root).is_err() {
            return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not store credential",
            );
        }
        let path = format!("{root}/{kind}.key");
        let temporary = format!("{path}.tmp");
        if std::fs::write(&temporary, format!("{}\n", secret.trim())).is_err()
            || std::fs::rename(&temporary, &path).is_err()
        {
            return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not store credential",
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        secret_path = Some(path);
    }
    let config = ConnectionConfig {
        kind,
        enabled: input.enabled,
        api_url: input.api_url,
        public_url: input.public_url,
        secret_path,
    };
    match store.upsert_connection(config) {
        Ok(()) => Json(json!({"saved": true})).into_response(),
        Err(error) => map_error(error),
    }
}

async fn test_connection(
    State(store): State<Store>,
    headers: HeaderMap,
    Path(kind): Path<String>,
) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    let Some(config) = (match store.connection(&kind) {
        Ok(value) => value,
        Err(error) => return map_error(error),
    }) else {
        return failure(StatusCode::NOT_FOUND, "connection is not configured");
    };
    let secret = config
        .secret_path
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    let client = reqwest::Client::new();
    let request = match kind.as_str() {
        "immich" => client
            .get(format!(
                "{}/api/server/ping",
                config.api_url.trim_end_matches('/')
            ))
            .header("x-api-key", secret.trim()),
        "dawarich" => client
            .get(format!(
                "{}/api/v1/visits",
                config.api_url.trim_end_matches('/')
            ))
            .query(&[
                ("start_at", "2003-04-18T19:47:00Z"),
                ("end_at", "2003-04-19T19:47:00Z"),
            ])
            .bearer_auth(secret.trim()),
        "msgvault" => client
            .get(format!(
                "{}/api/v1/health",
                config.api_url.trim_end_matches('/')
            ))
            .header("X-Api-Key", secret.trim()),
        "cinetrack" => client
            .get(format!(
                "{}/api/v1/history/",
                config.api_url.trim_end_matches('/')
            ))
            .query(&[("limit", "1"), ("flat", "true")])
            .header("X-API-Key", secret.trim()),
        "grafanamusicvis" => client
            .get(format!(
                "{}/api/datasources/uid/music/resources/music",
                config.api_url.trim_end_matches('/')
            ))
            .query(&[("limit", "1")]),
        _ => return failure(StatusCode::NOT_FOUND, "unsupported connection type"),
    };
    let result = request.send().await;
    let (ok, detail) = match result {
        Ok(response) if response.status().is_success() => (true, "Connected".to_owned()),
        Ok(response) => (false, format!("HTTP {}", response.status().as_u16())),
        Err(_) => (false, "Unreachable".to_owned()),
    };
    Json(ConnectionTest { ok, detail }).into_response()
}

async fn timeline(
    State(store): State<Store>,
    headers: HeaderMap,
    Query(query): Query<TimelineQuery>,
) -> Response {
    if let Err(response) = require_session(&store, &headers) {
        return response;
    }
    match store.timeline(query.from_ms, query.to_ms, query.pixels.clamp(1, 10000)) {
        Ok(page) => Json(page).into_response(),
        Err(e) => map_error(e),
    }
}

pub fn app(store: Store) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/journal", get(journal_page))
        .route("/app.css", get(css))
        .route("/app.js", get(js))
        .route("/timeline-state.mjs", get(timeline_state_js))
        .route("/api/status", get(status))
        .route("/api/setup", post(setup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/keys", post(issue_key))
        .route("/api/v1/events", post(ingest))
        .route("/api/settings/connections", get(list_connections))
        .route(
            "/api/settings/connections/{kind}",
            axum::routing::put(update_connection),
        )
        .route(
            "/api/settings/connections/{kind}/test",
            post(test_connection),
        )
        .route("/api/thumbnail/{asset_id}", get(thumbnail))
        .route("/api/timeline", get(timeline))
        .with_state(store)
}
