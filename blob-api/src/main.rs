//! HTTP + WebSocket server for The Blob that Ate the City.
//! Serves the built React client and the game API; persists rooms in SQLite.

use axum::Router;
use std::net::SocketAddr;
use tracing::info;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let app = Router::new().route("/api/health", axum::routing::get(health));
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("blob-api listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
