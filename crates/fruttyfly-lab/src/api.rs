//! Axum surface of the web lab.
//!
//! Every endpoint answers JSON (except `/` and `/app.js`, which serve the
//! thin UI glue), and every failure is `{ ok: false, error }` rather than a
//! panic: the lab is an observability tool first.

use std::convert::Infallible;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use fruttyfly_hub::{HubClient, UreqTransport};

use crate::state::{LabState, MeshOutcome, MeshTick, SharedLab};

/// The fly's populations, in group order (see `fruttyfly_core::circuits`).
const FLY_POPULATIONS: [(&str, usize); 7] = [
    ("sensory", fruttyfly_core::circuits::SENSORY),
    ("kenyon", fruttyfly_core::circuits::KENYON),
    ("mbon", fruttyfly_core::circuits::MBON),
    ("dan", fruttyfly_core::circuits::DAN),
    ("apl", fruttyfly_core::circuits::APL),
    ("heading", fruttyfly_core::circuits::HEADING),
    ("motor", fruttyfly_core::circuits::MOTOR),
];

/// Router over shared lab state.
pub fn router(lab: SharedLab) -> Router {
    // The API is gated by `require_token` when the lab runs with a token
    // (LAN mode); the page itself stays open so the token can be entered.
    let api = Router::new()
        .route("/api/lab/state", get(api_state))
        .route("/api/lab/console", get(api_console))
        .route("/api/lab/console/stream", get(api_console_stream))
        .route("/api/lab/raster", get(api_raster))
        .route("/api/lab/mesh", get(api_mesh).post(api_mesh_toggle))
        .route("/api/lab/mesh/tick", post(api_mesh_tick))
        .route("/api/lab/tick", post(api_tick))
        .route("/api/lab/train", post(api_train))
        .route("/api/lab/stimulus", post(api_stimulus))
        .route("/api/lab/affordance", post(api_affordance))
        .route("/api/lab/auto", post(api_auto))
        .route("/api/lab/learning", post(api_learning))
        .route("/api/lab/terminal", post(api_terminal))
        .route("/api/lab/bench", post(api_bench))
        .route("/api/lab/coding", post(api_coding))
        .route(
            "/api/lab/checkpoint",
            get(api_checkpoint_export).post(api_checkpoint),
        )
        .route("/api/lab/checkpoint/import", post(api_checkpoint_import))
        .route("/api/lab/connectome", get(api_connectome))
        .route(
            "/api/lab/connectome/validate",
            post(api_connectome_validate),
        )
        .route("/api/lab/reset", post(api_reset))
        .route_layer(middleware::from_fn_with_state(lab.clone(), require_token));
    Router::new()
        .route("/", get(index))
        .route("/app.js", get(app_js))
        .route("/fruttyfly_wasm.wasm", get(wasm_file))
        .route("/health", get(health))
        .merge(api)
        .with_state(lab)
}

/// Constant-time-ish token equality (length leaks, content does not).
fn token_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Gate the API when the lab runs with a token (LAN mode).
async fn require_token(
    State(lab): State<SharedLab>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    let expected = match LabState::lock(&lab) {
        Ok(l) => l.token.clone(),
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e })),
            )
                .into_response()
        }
    };
    if let Some(expected) = expected {
        let header = req
            .headers()
            .get("x-fruttyfly-token")
            .and_then(|v| v.to_str().ok());
        let query_token = req
            .uri()
            .query()
            .unwrap_or("")
            .split('&')
            .find_map(|kv| kv.strip_prefix("token="));
        let ok = [header, query_token]
            .into_iter()
            .flatten()
            .any(|t| token_eq(t, &expected));
        if !ok {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "ok": false, "error": "missing or bad lab token" })),
            )
                .into_response();
        }
    }
    next.run(req).await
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

/// The wasm brain built by `cargo xtask wasm`. Served from disk: the artifact
/// is gitignored, so a fresh checkout gets a clear 404 and the page keeps
/// working with the server brain (fail-open).
async fn wasm_file(State(lab): State<SharedLab>) -> Response {
    let path = match LabState::lock(&lab) {
        Ok(l) => l.wasm_path.clone(),
        Err(e) => return Json(json!({ "ok": false, "error": e })).into_response(),
    };
    match std::fs::read(&path) {
        Ok(bytes) => ([("content-type", "application/wasm")], bytes).into_response(),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "ok": false,
                "error": format!("wasm not built at {path}: {e} - run cargo xtask wasm"),
            })),
        )
            .into_response(),
    }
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

/// Server-sent console: every logged line is pushed as a `console` event.
async fn api_console_stream(
    State(lab): State<SharedLab>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = match LabState::lock(&lab) {
        Ok(l) => l.subscribe(),
        // Poisoned state: a closed stream is better than a panic.
        Err(_) => tokio::sync::broadcast::channel(1).0.subscribe(),
    };
    let stream = BroadcastStream::new(rx).map(|msg| {
        let data = match msg {
            Ok(line) => line.to_json().to_string(),
            Err(_) => json!({ "lagged": true }).to_string(),
        };
        Ok(Event::default().event("console").data(data))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Debug, Deserialize)]
struct RasterQuery {
    limit: Option<usize>,
}

async fn api_raster(State(lab): State<SharedLab>, Query(q): Query<RasterQuery>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(l) => Json(l.raster_json(q.limit.unwrap_or(120))),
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
    // Host/cluster load is best-effort: the mesh snapshot alone still renders
    // when /api/sys/metrics is slow or missing (fail-open).
    let sys = client.system().ok();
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
            "sys": sys,
            "capability": m.capability,
            "placement": fruttyfly_hub::placement::place_populations(&FLY_POPULATIONS, &m.capability),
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
struct MeshToggleReq {
    enabled: Option<bool>,
    budget_ms: Option<u64>,
    shards: Option<usize>,
    wait_secs: Option<u64>,
}

/// Mesh-brain knobs (MB-3): enable, latency budget, shards and group wait.
async fn api_mesh_toggle(
    State(lab): State<SharedLab>,
    Json(req): Json<MeshToggleReq>,
) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.mesh_toggle(req.enabled, req.budget_ms, req.shards, req.wait_secs)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

/// One mesh tick: prepare under the lock, run the hub round on the blocking
/// pool, apply under the lock. Falls back to a local tick when the mesh brain
/// is off/latched off or the round fails.
async fn api_mesh_tick(State(lab): State<SharedLab>) -> Json<Value> {
    let prepared = match LabState::lock(&lab) {
        Ok(mut l) => l.mesh_prepare(),
        Err(e) => return Json(json!({ "ok": false, "error": e })),
    };
    let round = match prepared {
        MeshTick::Local(v) => return Json(v),
        MeshTick::Round(r) => r,
    };
    let outcome = match tokio::task::spawn_blocking(move || round.run()).await {
        Ok(o) => o,
        Err(e) => MeshOutcome::failed(format!("join: {e}")),
    };
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.mesh_apply(outcome)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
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
struct AffordanceReq {
    affordance: String,
    reward: Option<f32>,
}

async fn api_affordance(
    State(lab): State<SharedLab>,
    Json(req): Json<AffordanceReq>,
) -> Json<Value> {
    let Some(a) = fruttyfly_core::Affordance::from_name(&req.affordance) else {
        return Json(json!({
            "ok": false,
            "error": format!("unknown affordance `{}`", req.affordance),
        }));
    };
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.set_affordance(a, req.reward)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct AutoReq {
    ticks_per_sec: u32,
}

async fn api_auto(State(lab): State<SharedLab>, Json(req): Json<AutoReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.set_auto(req.ticks_per_sec)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct LearningReq {
    enabled: bool,
}

async fn api_learning(State(lab): State<SharedLab>, Json(req): Json<LearningReq>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.set_learning(req.enabled)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct TerminalReq {
    cmd: String,
}

/// Fixed sandbox commands the terminal may run. There is no arbitrary shell:
/// the name picks one entry and the page never sends a program or arguments.
fn sandbox_command(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    match name {
        "cargo-check-core" => Some(("cargo", &["check", "-p", "fruttyfly-core"])),
        "cargo-version" => Some(("cargo", &["--version"])),
        "rustc-version" => Some(("rustc", &["--version"])),
        _ => None,
    }
}

async fn api_terminal(State(lab): State<SharedLab>, Json(req): Json<TerminalReq>) -> Json<Value> {
    let Some((program, args)) = sandbox_command(&req.cmd) else {
        return Json(json!({
            "ok": false,
            "error": format!("unknown sandbox command `{}`", req.cmd),
        }));
    };
    let cmd = req.cmd.clone();
    // cargo is slow and blocking: never on the async runtime.
    let result = tokio::task::spawn_blocking(move || {
        std::process::Command::new(program)
            .args(args)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
    })
    .await;
    let (ok, tail) = match result {
        Ok(Ok(out)) => {
            let mut text = String::from_utf8_lossy(&out.stderr).to_string();
            if text.trim().is_empty() {
                text = String::from_utf8_lossy(&out.stdout).to_string();
            }
            let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            let keep = lines.len().saturating_sub(8);
            lines.drain(..keep);
            (out.status.success(), lines.join("\n"))
        }
        Ok(Err(e)) => (false, format!("spawn {program}: {e}")),
        Err(e) => (false, format!("join: {e}")),
    };
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.terminal_result(&cmd, ok, &tail)),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Debug, Deserialize)]
struct CodingReq {
    rounds: Option<u32>,
    episodes: Option<u32>,
}
/// One coding episode's outcome.
struct CodingEpisode {
    rounds: Vec<Value>,
    tests_passed: usize,
    tests_total: usize,
    reward_sum: f32,
    solved: bool,
}

impl CodingEpisode {
    fn summary_json(&self) -> Value {
        json!({
            "rounds": self.rounds.len(),
            "solved": self.solved,
            "tests_passed": self.tests_passed,
            "tests_total": self.tests_total,
            "reward_sum": self.reward_sum,
        })
    }
}

/// One coding episode: multi-step, error-driven. The fly's policy picks a
/// patch arm, the cumulative patch set is written under `target/fly-sandbox`,
/// the real tests run, and the delta of passing tests pays the arm. The brain
/// is a policy over patches, not a code generator - it learns which patch fixes
/// which failing test, not how to write one.
async fn run_coding_episode(lab: &SharedLab, rounds: u32) -> Result<CodingEpisode, String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fly-sandbox");
    let mut applied: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    let mut last_passed = 0usize;
    let mut total = 0usize;
    let mut reward_sum = 0f32;
    let mut last_source = crate::sandbox::project_source(&[]);
    // Round 1 is blind; later rounds read the failing tests and only offer the
    // arms that can address them (empty set falls back to all arms).
    let mut candidates: Vec<usize> = (0..crate::sandbox::ACTIONS.len()).collect();
    for _ in 0..rounds {
        let action = match LabState::lock(lab) {
            Ok(mut l) => {
                let org = &mut l.organism;
                org.policy.choose_from(&mut org.rng, &candidates).index()
            }
            Err(e) => return Err(e),
        };
        let repeated = applied.contains(&action);
        if !repeated {
            applied.push(action);
        }
        let run_dir = dir.clone();
        let patch_set = applied.clone();
        let run = tokio::task::spawn_blocking(move || {
            crate::sandbox::write_project(&run_dir, &patch_set)
                .map_err(|e| format!("write sandbox: {e}"))?;
            crate::sandbox::run_tests(&run_dir)
        })
        .await;
        let (passed, failed, failed_bugs, tail) = match run {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => return Err(e),
            Err(e) => return Err(format!("join: {e}")),
        };
        total = passed + failed;
        candidates = crate::sandbox::candidate_arms(&failed_bugs, &applied);
        if candidates.is_empty() {
            // Blind phase (a compile error hides the failing tests): offer the
            // unapplied arms ordered by learned value, so the survey tries the
            // promising patch first instead of the lowest index (R2).
            candidates = crate::sandbox::fallback_arms(&applied);
            if let Ok(l) = LabState::lock(lab) {
                let values: Vec<f32> = fruttyfly_core::Affordance::ALL
                    .iter()
                    .map(|a| l.organism.policy.value(*a))
                    .collect();
                candidates = crate::sandbox::order_by_value(&candidates, &values);
            }
        }
        let source = crate::sandbox::project_source(&applied);
        let diff = crate::sandbox::line_diff(&last_source, &source);
        last_source = source;
        // A compile error hides the failing tests: `run_tests` reports the bug
        // count with no names. That round is not waste (R3).
        let tests_ran = failed == 0 || !failed_bugs.is_empty();
        let reward = crate::sandbox::round_reward(passed, last_passed, tests_ran, repeated);
        reward_sum += reward;
        let gained = passed > last_passed;
        last_passed = passed;
        let name = crate::sandbox::ACTIONS.get(action).copied().unwrap_or("?");
        if let Ok(mut l) = LabState::lock(lab) {
            if let Some(a) = fruttyfly_core::Affordance::from_index(action) {
                // The fly experiences the coding outcome: baseline -> dopamine
                // -> MBON stimulation, and apply_reward also updates the policy
                // (so no separate reinforce here).
                l.organism.current_affordance = a;
                l.organism.apply_reward(reward);
            }
            l.log(
                "code",
                format!(
                    "round {}: {name} -> {passed}/{total} tests ({reward:+.1})",
                    out.len() + 1
                ),
            );
            if gained {
                for line in diff.lines() {
                    l.log("patch", line.to_string());
                }
            }
        }
        out.push(json!({
            "action": name,
            "passed": failed == 0,
            "tests_passed": passed,
            "tests_total": total,
            "reward": reward,
            "fixed": crate::sandbox::fixed_functions(&applied),
            "failing": failed_bugs,
            "diff": diff,
            "source": crate::sandbox::project_source(&applied),
            "tail": tail,
        }));
        if failed == 0 {
            break;
        }
    }
    Ok(CodingEpisode {
        solved: total > 0 && out.last().is_some_and(|r| r["passed"] == json!(true)),
        rounds: out,
        tests_passed: last_passed,
        tests_total: total,
        reward_sum,
    })
}

/// Coding episodes: run `episodes` back-to-back (the policy persists between
/// them) and report the per-episode curve plus the last episode in detail.
async fn api_coding(State(lab): State<SharedLab>, Json(req): Json<CodingReq>) -> Json<Value> {
    let rounds = req.rounds.unwrap_or(6).clamp(1, 20);
    let episodes = req.episodes.unwrap_or(1).clamp(1, 20);
    let mut summaries = Vec::new();
    let mut last: Option<CodingEpisode> = None;
    for _ in 0..episodes {
        match run_coding_episode(&lab, rounds).await {
            Ok(ep) => {
                summaries.push(ep.summary_json());
                last = Some(ep);
            }
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        }
    }
    let Some(last) = last else {
        return Json(json!({ "ok": false, "error": "no episode ran" }));
    };
    let policy = match LabState::lock(&lab) {
        Ok(l) => fruttyfly_core::Affordance::ALL
            .iter()
            .map(|a| {
                json!({
                    "affordance": a.as_str(),
                    "value": l.organism.policy.value(*a),
                    "count": l.organism.policy.count(*a),
                })
            })
            .collect::<Vec<_>>(),
        Err(_) => Vec::new(),
    };
    Json(json!({
        "ok": true,
        "episodes": summaries,
        "rounds": last.rounds,
        "tests_passed": last.tests_passed,
        "tests_total": last.tests_total,
        "policy": policy,
    }))
}

#[derive(Debug, Deserialize)]
struct BenchReq {
    kind: String,
    seeds: Option<u32>,
    ticks: Option<u64>,
    episodes: Option<u32>,
}

/// The two research instruments from the terminal, run off the async runtime.
/// Short defaults keep the page responsive; the verdict is allowed to be
/// "no clear effect" - that is a result, not a failure.
async fn api_bench(State(lab): State<SharedLab>, Json(req): Json<BenchReq>) -> Json<Value> {
    let kind = req.kind.clone();
    let seeds = req.seeds.unwrap_or(1).clamp(1, 10);
    let ticks = req.ticks.unwrap_or(300).clamp(50, 5000);
    let episodes = req.episodes.unwrap_or(2).clamp(1, 20);
    let run = tokio::task::spawn_blocking(move || match kind.as_str() {
        "learn" => serde_json::to_value(fruttyfly_core::run_learning_benchmark(seeds, ticks)),
        "foraging" => serde_json::to_value(fruttyfly_core::run_foraging_benchmark(
            seeds, episodes, ticks,
        )),
        _ => Ok(json!(null)),
    })
    .await;
    let bench = match run {
        Ok(Ok(v)) if !v.is_null() => v,
        Ok(Ok(_)) => {
            return Json(json!({
                "ok": false,
                "error": format!("unknown bench kind `{}` (learn|foraging)", req.kind),
            }))
        }
        Ok(Err(e)) => return Json(json!({ "ok": false, "error": e.to_string() })),
        Err(e) => return Json(json!({ "ok": false, "error": format!("join: {e}") })),
    };
    let verdict = bench["verdict"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            bench["rows"].as_array().and_then(|rows| {
                rows.first()
                    .and_then(|r| r["verdict"].as_str())
                    .map(str::to_string)
            })
        })
        .unwrap_or_else(|| "-".to_string());
    if let Ok(mut l) = LabState::lock(&lab) {
        l.log(
            "bench",
            format!(
                "{} bench seeds={seeds} ticks={ticks}{} -> {verdict}",
                req.kind,
                if req.kind == "foraging" {
                    format!(" episodes={episodes}")
                } else {
                    String::new()
                }
            ),
        );
    }
    Json(json!({ "ok": true, "kind": req.kind, "verdict": verdict, "bench": bench }))
}

#[derive(Debug, Deserialize)]
struct CheckpointReq {
    action: String,
}

async fn api_checkpoint(
    State(lab): State<SharedLab>,
    Json(req): Json<CheckpointReq>,
) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(match req.action.as_str() {
            "save" => l.save_checkpoint(),
            "load" => l.load_checkpoint(),
            other => json!({
                "ok": false,
                "error": format!("unknown checkpoint action `{other}` (save|load)"),
            }),
        }),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn api_checkpoint_export(State(lab): State<SharedLab>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(l) => Json(l.checkpoint_json()),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn api_checkpoint_import(
    State(lab): State<SharedLab>,
    Json(cp): Json<fruttyfly_core::Checkpoint>,
) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(mut l) => Json(l.import_checkpoint(cp)),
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

/// Export the living brain's topology (neurons + weighted edges + dt).
/// Read-only: the checkpoint is the state container and the topology is
/// seed-derived, so nothing replaces a running brain from JSON.
async fn api_connectome(State(lab): State<SharedLab>) -> Json<Value> {
    match LabState::lock(&lab) {
        Ok(l) => {
            let cfg = l.organism.brain.net.to_config();
            Json(json!({
                "ok": true,
                "neurons": cfg.neurons.len(),
                "edges": cfg.edges.len(),
                "connectome": cfg,
            }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

/// Validate an imported `ConnectomeConfig` JSON (fail-loud) with the same
/// reader the CLI uses and report its shape.
async fn api_connectome_validate(body: String) -> Json<Value> {
    match fruttyfly_core::Connectome::from_json(&body) {
        Ok(c) => Json(json!({
            "ok": true,
            "neurons": c.neurons().len(),
            "edges": c.edge_count(),
        })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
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

    #[tokio::test]
    async fn token_gates_the_api_but_not_the_page() {
        let lab = LabState::shared(1);
        LabState::lock(&lab).unwrap().token = Some("deadbeef".into());
        let app = router(lab);
        let no = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/state")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no.status(), StatusCode::UNAUTHORIZED);
        let query = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/state?token=deadbeef")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(query.status(), StatusCode::OK);
        let header = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/state")
                    .header("x-fruttyfly-token", "deadbeef")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(header.status(), StatusCode::OK);
        let page = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(page.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn console_stream_is_sse() {
        let app = router(LabState::shared(1));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/lab/console/stream")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let ct = res.headers().get("content-type").unwrap().to_str().unwrap();
        assert!(ct.starts_with("text/event-stream"), "{ct}");
    }

    #[tokio::test]
    async fn raster_endpoint_returns_rows() {
        let lab = LabState::shared(2);
        LabState::lock(&lab).unwrap().tick(20);
        let app = router(lab);
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/lab/raster?limit=5")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert!(v["steps"].as_u64().unwrap() <= 5);
        assert_eq!(v["groups"].as_array().unwrap().len(), 7);
    }

    #[tokio::test]
    async fn affordance_endpoint_selects_and_rejects_unknown() {
        let lab = LabState::shared(2);
        let app = router(lab.clone());
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/affordance")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"affordance":"checkpoint","reward":0.5}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert_eq!(
            LabState::lock(&lab).unwrap().organism.current_affordance,
            fruttyfly_core::Affordance::Checkpoint
        );
        let bad = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/affordance")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"affordance":"nope"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(bad).await["ok"], false);
    }

    #[tokio::test]
    async fn auto_endpoint_sets_the_rate() {
        let lab = LabState::shared(1);
        let app = router(lab.clone());
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/auto")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"ticks_per_sec":20}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["auto_ticks_per_sec"], 20);
        assert_eq!(LabState::lock(&lab).unwrap().auto_ticks_per_sec, 20);
    }

    #[tokio::test]
    async fn learning_endpoint_freezes_and_unfreezes() {
        let lab = LabState::shared(1);
        let app = router(lab.clone());
        let post = |body: &'static str| {
            app.clone().oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/learning")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
        };
        let frozen = body_json(post(r#"{"enabled":false}"#).await.unwrap()).await;
        assert_eq!(frozen["enabled"], false);
        assert!(!LabState::lock(&lab).unwrap().organism.learning_enabled);
        let warm = body_json(post(r#"{"enabled":true}"#).await.unwrap()).await;
        assert_eq!(warm["enabled"], true);
        assert!(LabState::lock(&lab).unwrap().organism.learning_enabled);
    }

    #[tokio::test]
    async fn bench_endpoint_runs_the_learning_benchmark() {
        let app = router(LabState::shared(1));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/bench")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"kind":"learn","seeds":1,"ticks":50}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert_eq!(v["bench"]["seeds"], 1);
        assert!(v["bench"]["verdict"].is_string());
    }

    #[tokio::test]
    async fn bench_endpoint_rejects_an_unknown_kind() {
        let app = router(LabState::shared(1));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/bench")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"kind":"nope"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(res).await["ok"], false);
    }

    #[tokio::test]
    async fn connectome_endpoint_exports_and_validates() {
        let lab = LabState::shared(1);
        let app = router(lab);
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/connectome")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert!(v["neurons"].as_u64().unwrap() > 0);
        assert!(v["edges"].as_u64().unwrap() > 0);
        // A pasted config validates through the core reader.
        let exported = v["connectome"].to_string();
        let good = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/connectome/validate")
                    .body(Body::from(exported))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(good).await["ok"], true);
        // Garbage is rejected loudly, never silently.
        let bad = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/connectome/validate")
                    .body(Body::from("not json"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(bad).await["ok"], false);
    }

    #[tokio::test]
    async fn checkpoint_export_import_roundtrips_the_fly() {
        let lab = LabState::shared(3);
        {
            let mut l = LabState::lock(&lab).unwrap();
            l.tick(5);
        }
        let app = router(lab);
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/checkpoint")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true);
        assert_eq!(v["tick"], 5);
        assert_eq!(v["seed"], 3);
        let cp = v["checkpoint"].clone();
        // Import into a different lab: the fly arrives at the same tick.
        let other = router(LabState::shared(9));
        let res = other
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/checkpoint/import")
                    .header("content-type", "application/json")
                    .body(Body::from(cp.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["tick"], 5);
        assert_eq!(v["seed"], 3);
    }

    #[tokio::test]
    async fn checkpoint_import_rejects_a_bad_version() {
        let lab = LabState::shared(1);
        let app = router(lab);
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/lab/checkpoint")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut cp = body_json(res).await["checkpoint"].clone();
        cp["version"] = json!(99);
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/checkpoint/import")
                    .header("content-type", "application/json")
                    .body(Body::from(cp.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("version"), "{v}");
    }

    #[tokio::test]
    async fn checkpoint_endpoint_rejects_unknown_actions() {
        let app = router(LabState::shared(1));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/checkpoint")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"action":"nuke"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("unknown"));
    }

    #[test]
    fn sandbox_allowlist_is_closed() {
        assert!(sandbox_command("cargo-check-core").is_some());
        assert!(sandbox_command("cargo-version").is_some());
        assert!(sandbox_command("rm -rf /").is_none());
        assert!(sandbox_command("").is_none());
    }

    #[tokio::test]
    async fn terminal_rejects_unknown_commands() {
        let app = router(LabState::shared(1));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/lab/terminal")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"cmd":"powershell"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let v = body_json(res).await;
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("unknown"));
    }

    #[tokio::test]
    async fn wasm_file_serves_the_artifact_or_404() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-wasm.wasm");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"\0asm-test").unwrap();
        let lab = LabState::shared(1);
        LabState::lock(&lab).unwrap().wasm_path = path.to_string_lossy().to_string();
        let app = router(lab);
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/fruttyfly_wasm.wasm")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers().get("content-type").unwrap(),
            "application/wasm"
        );

        let lab = LabState::shared(1);
        LabState::lock(&lab).unwrap().wasm_path = path
            .with_file_name("missing-wasm.wasm")
            .to_string_lossy()
            .to_string();
        let app = router(lab);
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/fruttyfly_wasm.wasm")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert_eq!(body_json(res).await["ok"], false);
    }
}
