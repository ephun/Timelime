use std::{env, net::SocketAddr};
use timelime::{Store, app};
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
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("bind address");
    tracing::info!(%address, "Timelime listening");
    axum::serve(listener, app(store))
        .await
        .expect("serve Timelime");
}
