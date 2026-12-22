use std::{env, fs, net::SocketAddr, time::Duration};
use timelime::{Store, app, sync_dawarich_once, sync_immich_once, sync_msgvault_once};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "timelime=info,tower_http=info".into()),
        )
        .init();
    let database = env::var("TIMELIME_DATABASE").unwrap_or_else(|_| "timelime.db".into());
    let address: SocketAddr = env::var("TIMELIME_ADDRESS")
        .unwrap_or_else(|_| "127.0.0.1:6180".into())
        .parse()
        .expect("valid TIMELIME_ADDRESS");
    let store = Store::open(database).expect("open database");
    if let (Ok(api_url), Ok(public_url), Ok(key_file)) = (
        env::var("TIMELIME_IMMICH_URL"),
        env::var("TIMELIME_IMMICH_PUBLIC_URL"),
        env::var("TIMELIME_IMMICH_API_KEY_FILE"),
    ) {
        match fs::read_to_string(&key_file) {
            Ok(api_key) => {
                let sync_store = store.clone();
                let interval = env::var("TIMELIME_IMMICH_SYNC_SECONDS")
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(300)
                    .max(30);
                tokio::spawn(async move {
                    loop {
                        match sync_immich_once(&sync_store, &api_url, &public_url, api_key.trim())
                            .await
                        {
                            Ok(count) => tracing::info!(count, "Immich metadata synchronized"),
                            Err(error) => tracing::warn!(%error, "Immich synchronization failed"),
                        }
                        tokio::time::sleep(Duration::from_secs(interval)).await;
                    }
                });
            }
            Err(error) => tracing::warn!(%error, "Immich API key file could not be read"),
        }
    }
    if let (Ok(api_url), Ok(public_url), Ok(key_file)) = (
        env::var("TIMELIME_DAWARICH_URL"),
        env::var("TIMELIME_DAWARICH_PUBLIC_URL"),
        env::var("TIMELIME_DAWARICH_API_KEY_FILE"),
    ) {
        match fs::read_to_string(&key_file) {
            Ok(api_key) => {
                let sync_store = store.clone();
                let interval = env::var("TIMELIME_DAWARICH_SYNC_SECONDS")
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(300)
                    .max(30);
                tokio::spawn(async move {
                    loop {
                        match sync_dawarich_once(&sync_store, &api_url, &public_url, api_key.trim())
                            .await
                        {
                            Ok(count) => tracing::info!(count, "Dawarich visits synchronized"),
                            Err(error) => tracing::warn!(%error, "Dawarich synchronization failed"),
                        }
                        tokio::time::sleep(Duration::from_secs(interval)).await;
                    }
                });
            }
            Err(error) => tracing::warn!(%error, "Dawarich API key file could not be read"),
        }
    }
    if let (Ok(api_url), Ok(public_url), Ok(key_file)) = (
        env::var("TIMELIME_MSGVAULT_URL"),
        env::var("TIMELIME_MSGVAULT_PUBLIC_URL"),
        env::var("TIMELIME_MSGVAULT_API_KEY_FILE"),
    ) {
        match fs::read_to_string(&key_file) {
            Ok(api_key) => {
                let sync_store = store.clone();
                let interval = env::var("TIMELIME_MSGVAULT_SYNC_SECONDS")
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(300)
                    .max(30);
                tokio::spawn(async move {
                    loop {
                        match sync_msgvault_once(&sync_store, &api_url, &public_url, api_key.trim())
                            .await
                        {
                            Ok(count) => tracing::info!(count, "msgvault metadata synchronized"),
                            Err(error) => tracing::warn!(%error, "msgvault synchronization failed"),
                        }
                        tokio::time::sleep(Duration::from_secs(interval)).await;
                    }
                });
            }
            Err(error) => tracing::warn!(%error, "msgvault API key file could not be read"),
        }
    }
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("bind address");
    tracing::info!(%address, "Timelime listening");
    axum::serve(listener, app(store))
        .await
        .expect("serve Timelime");
}
