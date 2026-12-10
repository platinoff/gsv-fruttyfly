//! Web lab for the digital fly.
//!
//! `router` is the whole HTTP surface; `serve` binds it. The page is thin
//! HTML/JS glue that polls JSON - no JS framework, no npm.

pub mod api;
pub mod state;

pub use api::router;
pub use state::{LabState, SharedLab};

/// Bind the lab on `addr` and serve until the process stops.
pub async fn serve(lab: SharedLab, addr: std::net::SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router(lab)).await
}
