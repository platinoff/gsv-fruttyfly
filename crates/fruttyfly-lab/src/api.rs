//! Axum surface of the web lab.
//!
//! Every endpoint answers JSON (except `/` and `/app.js`, which serve the
//! thin UI glue), and every failure is `{ ok: false, error }` rather than a
//! panic: the lab is an observability tool first.

use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use fruttyfly_hub::{HubClient, UreqTransport};

use crate::state::{LabState, SharedLab};

/// Router over shared lab state.
pub fn router(lab: SharedLab) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.js", get(app_js))
        .route("/health", get(health))
        .route("/api/lab/state", get(api_state))
        .route("/api/lab/console", get(api_console))
        .route("/api/lab/mesh", get(api_mesh))
        .route("/api/lab/tick", post(api_tick))
        .route("/api/lab/train", post(api_train))
        .route("/api/lab/stimulus", post(api_stimulus))
        .route("/api/lab/reset", post(api_reset))
        .with_state(lab)
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../../../web/index.html"))
}

async fn app_js() -> Response {
    (
        [("content-type", "text/javascript; charset=utf-8")],
        include_str!("../../../web/app.js"),
    )
        .into_response()
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "product": "gsv-fruttyfly",
        "version": fruttyfly_core::VERSION,
        "role": "digital-fly-web-lab",
    }))
}

async fn api_state(State(lab): State<SharedLab>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(l) => Json(l.snapshot()),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct ConsoleQuery {
    since: Option<u64>,
}

async fn api_console(State(lab): State<SharedLab>, Query(q): Query<ConsoleQuery>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(l) => Json(l.console_since(q.since.unwrap_or(0))),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn api_mesh(State(lab): State<SharedLab>) -> Json<Value> {
    let hub = match LabState::lock(&lab) {
        Ok(l) => l.hub.clone(),
        Err(e) => return Json(json!({ "ok": false, "error": e })),
    };
    let client = HubClient::new(UreqTransport::with_timeout(
        hub.clone(),
        std::time::Duration::from_secs(3),
    ));
    match client.mesh() {
        Ok(m) => Json(json!({
            "ok": true,
            "hub": hub,
            "alive": m.alive(),
            "ready_alive": m.ready_alive(),
            "queued": m.queued,
            "claimed": m.claimed,
            "done": m.done,
            "failed": m.failed,
            "best_peer": m.best_peer,
            "peers": m.peers.iter().map(|p| json!({
                "peer_id": p.peer_id,
                "adapter": p.adapter,
                "device_class": p.device_class,
                "alive": p.alive,
                "ready": p.ready,
                "age_secs": p.age_secs,
            })).collect::<Vec<_>>(),
        })),
        Err(e) => Json(json!({ "ok": false, "hub": hub, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct TickReq {
    steps: Option<usize>,
}

async fn api_tick(State(lab): State<SharedLab>, Json(req): Json<TickReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => {
            let reports = l.tick(req.steps.unwrap_or(1));
            let last = reports.last().cloned();
            Json(json!({ "ok": true, "ticks": reports.len(), "last": last }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct TrainReq {
    ticks: Option<u64>,
}

async fn api_train(State(lab): State<SharedLab>, Json(req): Json<TrainReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => {
            let episode = l.train(req.ticks.unwrap_or(200));
            Json(json!({ "ok": true, "episode": episode }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct StimulusReq {
    reward: Option<f32>,
}

async fn api_stimulus(State(lab): State<SharedLab>, Json(req): Json<StimulusReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.stimulus(req.reward.unwrap_or(0.25))),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct ResetReq {
    seed: Option<u64>,
}

async fn api_reset(State(lab): State<SharedLab>, Json(req): Json<ResetReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => {
            let seed = req.seed.unwrap_or(l.seed);
            l.reset(seed);
            Json(json!({ "ok": true, "seed": seed }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    async fn body_json(res: Response) -> Value {
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn state_endpoint_serves_a_snapshot() {
        let app = router(LabState::shared(7));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/lab/state")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert!(v["fly"].is_object());
    }

    #[tokio::test]
    async fn tick_endpoint_advances_the_fly() {
        let lab = LabState::shared(7);
        let app = router(lab.clone());
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/tick")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"steps":5}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ticks"], 5);
        assert_eq!(LabState::lock(&lab).unwrap().organism.tick, 5);
    }

    #[tokio::test]
    async fn page_and_health_are_served() {
        let app = router(LabState::shared(1));
        let page = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let health = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(health).await;
        assert_eq!(v["product"], "gsv-fruttyfly");
    }

    #[tokio::test]
    async fn mesh_endpoint_fails_open_without_a_hub() {
        let lab = LabState::shared(1);
        {
            let mut l = LabState::lock(&lab).unwrap();
            // Reserved port: nothing listens there in tests.
            l.hub = "http://127.0.0.1:9".to_string();
        }
        let app = router(lab);
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/lab/mesh")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], false);
        assert!(v["error"].is_string());
    }
}
