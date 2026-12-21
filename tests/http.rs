use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use timelime::{Store, app};
use tower::ServiceExt;

async fn json_response(
    app: axum::Router,
    request: Request<Body>,
) -> (StatusCode, Value, Option<String>) {
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let cookie = response
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = to_bytes(response.into_body(), 1_000_000).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value, cookie)
}

#[tokio::test]
async fn setup_login_key_and_ingest_form_an_authenticated_vertical_slice() {
    let store = Store::memory().unwrap();
    let router = app(store);
    let setup = Request::post("/api/setup")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"username":"owner","password":"correct horse battery staple"}).to_string(),
        ))
        .unwrap();
    assert_eq!(
        json_response(router.clone(), setup).await.0,
        StatusCode::CREATED
    );

    let login = Request::post("/api/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"username":"owner","password":"correct horse battery staple"}).to_string(),
        ))
        .unwrap();
    let (status, _, cookie) = json_response(router.clone(), login).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let cookie = cookie.unwrap().split(';').next().unwrap().to_owned();

    let issue = Request::post("/api/keys")
        .header("cookie", &cookie)
        .header("content-type", "application/json")
        .body(Body::from(json!({"name":"Immich"}).to_string()))
        .unwrap();
    let (status, key, _) = json_response(router.clone(), issue).await;
    assert_eq!(status, StatusCode::CREATED);

    let ingest = Request::post("/api/v1/events").header("authorization", format!("Bearer {}", key["secret"].as_str().unwrap())).header("content-type", "application/json").body(Body::from(json!({"external_id":"1","source":"immich","kind":"photo","title":"Lake","start_ms":1000,"url":"https://immich.local/photos/1","entities":["person:Ethan"]}).to_string())).unwrap();
    assert_eq!(
        json_response(router.clone(), ingest).await.0,
        StatusCode::CREATED
    );

    let timeline = Request::get("/api/timeline?from_ms=0&to_ms=2000&pixels=800")
        .header("cookie", cookie)
        .body(Body::empty())
        .unwrap();
    let (status, page, _) = json_response(router, timeline).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["entities"][0], "person:ethan");
}

#[tokio::test]
async fn timeline_rejects_anonymous_requests() {
    let router = app(Store::memory().unwrap());
    let request = Request::get("/api/timeline?from_ms=0&to_ms=1&pixels=1")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        json_response(router, request).await.0,
        StatusCode::UNAUTHORIZED
    );
}
