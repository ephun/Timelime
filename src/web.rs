use crate::{Error, EventInput, Store};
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
        .route("/api/thumbnail/{asset_id}", get(thumbnail))
        .route("/api/timeline", get(timeline))
        .with_state(store)
}
