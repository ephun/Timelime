use std::{env, fs, net::SocketAddr, time::Duration};
use timelime::{
    ConnectionConfig, Store, app, sync_cinetrack_once, sync_dawarich_once, sync_gmv_once,
    sync_immich_once, sync_msgvault_once,
};
use tracing_subscriber::EnvFilter;

fn seed_connection(
    store: &Store,
    kind: &str,
    url_variable: &str,
    public_variable: &str,
    key_variable: Option<&str>,
) {
    if store.connection(kind).ok().flatten().is_some() {
        return;
    }
    let (Ok(api_url), Ok(public_url)) = (env::var(url_variable), env::var(public_variable)) else {
        return;
    };
    let secret_path = key_variable.and_then(|variable| env::var(variable).ok());
    if let Err(error) = store.upsert_connection(ConnectionConfig {
        kind: kind.into(),
        enabled: true,
        api_url,
        public_url,
        secret_path,
    }) {
        tracing::warn!(%kind, %error, "connection seed failed");
    }
}

fn spawn_connector(store: Store, kind: &'static str, interval: Duration) {
    tokio::spawn(async move {
        loop {
            if let Ok(Some(config)) = store.connection(kind)
                && config.enabled
            {
                let key = config
                    .secret_path
                    .as_deref()
                    .and_then(|path| fs::read_to_string(path).ok())
                    .unwrap_or_default();
                let result = match kind {
                    "immich" => {
                        sync_immich_once(&store, &config.api_url, &config.public_url, key.trim())
                            .await
                    }
                    "dawarich" => {
                        sync_dawarich_once(&store, &config.api_url, &config.public_url, key.trim())
                            .await
                    }
                    "msgvault" => {
                        sync_msgvault_once(&store, &config.api_url, &config.public_url, key.trim())
                            .await
                    }
                    "cinetrack" => {
                        sync_cinetrack_once(&store, &config.api_url, &config.public_url, key.trim())
                            .await
                    }
                    "grafanamusicvis" => {
                        sync_gmv_once(&store, &config.api_url, &config.public_url).await
                    }
                    _ => unreachable!(),
                };
                match result {
                    Ok(count) => tracing::info!(%kind, count, "connection synchronized"),
                    Err(error) => {
                        tracing::warn!(%kind, %error, "connection synchronization failed")
                    }
                }
            }
            tokio::time::sleep(interval).await;
        }
    });
}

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

    seed_connection(
        &store,
        "immich",
        "TIMELIME_IMMICH_URL",
        "TIMELIME_IMMICH_PUBLIC_URL",
        Some("TIMELIME_IMMICH_API_KEY_FILE"),
    );
    seed_connection(
        &store,
        "dawarich",
        "TIMELIME_DAWARICH_URL",
        "TIMELIME_DAWARICH_PUBLIC_URL",
        Some("TIMELIME_DAWARICH_API_KEY_FILE"),
    );
    seed_connection(
        &store,
        "msgvault",
        "TIMELIME_MSGVAULT_URL",
        "TIMELIME_MSGVAULT_PUBLIC_URL",
        Some("TIMELIME_MSGVAULT_API_KEY_FILE"),
    );
    seed_connection(
        &store,
        "cinetrack",
        "TIMELIME_CINETRACK_URL",
        "TIMELIME_CINETRACK_PUBLIC_URL",
        Some("TIMELIME_CINETRACK_API_KEY_FILE"),
    );
    seed_connection(
        &store,
        "grafanamusicvis",
        "TIMELIME_GMV_URL",
        "TIMELIME_GMV_PUBLIC_URL",
        None,
    );

    let interval = Duration::from_secs(
        env::var("TIMELIME_SYNC_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(300_u64)
            .max(30),
    );
    for kind in [
        "immich",
        "dawarich",
        "msgvault",
        "cinetrack",
        "grafanamusicvis",
    ] {
        spawn_connector(store.clone(), kind, interval);
    }

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("bind address");
    tracing::info!(%address, "Timelime listening");
    axum::serve(listener, app(store))
        .await
        .expect("serve Timelime");
}
