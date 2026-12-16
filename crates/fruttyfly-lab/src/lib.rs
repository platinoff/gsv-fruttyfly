//! Web lab for the digital fly.
//!
//! `router` is the whole HTTP surface; `serve` binds it. The page is thin
//! HTML/JS glue that polls JSON - no JS framework, no npm.

pub mod api;
pub mod sandbox;
pub mod state;

#[cfg(feature = "topcoat-ui")]
pub mod topcoat_ui;

pub use api::router;
pub use state::{LabState, SharedLab};

use std::time::Duration;

/// Bind the lab on `addr` and serve until the process stops.
pub async fn serve(lab: SharedLab, addr: std::net::SocketAddr) -> std::io::Result<()> {
    spawn_auto_ticker(lab.clone());
    let listener = tokio::net::TcpListener::bind(addr).await?;
    #[cfg(feature = "topcoat-ui")]
    {
        topcoat::serve(listener, topcoat_ui::topcoat_router(router(lab))).await
    }
    #[cfg(not(feature = "topcoat-ui"))]
    {
        axum::serve(listener, router(lab)).await
    }
}

/// Autonomous life: every 50 ms, tick the fly by the configured rate.
///
/// The rate lives in the shared state, so the page turns it on and off with
/// one POST; a poisoned lock just ends the ticker (the lab stays up).
fn spawn_auto_ticker(lab: SharedLab) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(50));
        let mut acc = 0u32;
        loop {
            interval.tick().await;
            let Ok(mut state) = LabState::lock(&lab) else {
                break;
            };
            let rate = state.auto_ticks_per_sec;
            if rate == 0 {
                acc = 0;
                continue;
            }
            acc += rate;
            let n = acc / 20;
            acc -= n * 20;
            if n > 0 {
                let _ = state.tick(n as usize);
            }
        }
    });
}
