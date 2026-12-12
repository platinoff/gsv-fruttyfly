//! Shared lab state: one fly, a console ring, and the JSON the page polls.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use fruttyfly_core::{Affordance, Checkpoint, Organism, TickReport};
use fruttyfly_hub::{forward, HubClient, UreqTransport};
use serde_json::{json, Value};
use tokio::sync::broadcast;

/// Console lines kept in memory.
pub const CONSOLE_CAP: usize = 400;
/// Console events buffered for SSE subscribers that fall behind.
pub const EVENT_CAP: usize = 256;
/// Hard cap on ticks per HTTP request (the UI stays responsive).
pub const MAX_TICKS_PER_CALL: usize = 1_000;

/// One console line.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleLine {
    pub seq: u64,
    pub tick: u64,
    pub level: &'static str,
    pub msg: String,
}

impl ConsoleLine {
    pub fn to_json(&self) -> Value {
        json!({ "seq": self.seq, "tick": self.tick, "level": self.level, "msg": self.msg })
    }
}

/// Mesh-brain knobs and honest counters (MB-3).
///
/// The mesh round-trip is seconds-scale, so the mesh brain is a deliberate
/// latency experiment: off by default, budgeted, and latched off after two
/// budget overruns or two failed rounds - the fly must not starve.
#[derive(Debug, Clone)]
pub struct MeshBrain {
    pub enabled: bool,
    /// Wall-time budget for one distributed tick.
    pub budget_ms: u64,
    pub shards: usize,
    pub wait_secs: u64,
    /// Set when the stop rule tripped; cleared by re-enabling.
    pub stopped_reason: Option<String>,
    pub rounds: u64,
    pub ok: u64,
    pub failed: u64,
    pub overruns: u64,
    pub last_wall_ms: f64,
    pub total_wall_ms: f64,
}

impl Default for MeshBrain {
    fn default() -> Self {
        Self {
            enabled: false,
            budget_ms: 120_000,
            shards: 2,
            wait_secs: 60,
            stopped_reason: None,
            rounds: 0,
            ok: 0,
            failed: 0,
            overruns: 0,
            last_wall_ms: 0.0,
            total_wall_ms: 0.0,
        }
    }
}

impl MeshBrain {
    /// Mean wall time over the rounds that ran.
    pub fn mean_wall_ms(&self) -> f64 {
        if self.rounds == 0 {
            0.0
        } else {
            self.total_wall_ms / self.rounds as f64
        }
    }

    /// Effective mesh ticks per second (honest: far below the local rate).
    pub fn ticks_per_sec(&self) -> f64 {
        if self.last_wall_ms <= 0.0 {
            0.0
        } else {
            1000.0 / self.last_wall_ms
        }
    }

    /// Record one round and enforce the stop rule; returns the stop reason
    /// when the mesh brain is latched off.
    pub fn note_round(&mut self, wall_ms: f64, ok: bool) -> Option<String> {
        self.rounds += 1;
        self.last_wall_ms = wall_ms;
        self.total_wall_ms += wall_ms;
        if ok {
            self.ok += 1;
        } else {
            self.failed += 1;
        }
        if wall_ms > self.budget_ms as f64 {
            self.overruns += 1;
        }
        if self.stopped_reason.is_none() {
            if self.overruns >= 2 {
                self.stopped_reason = Some(format!(
                    "latency budget {} ms exceeded twice",
                    self.budget_ms
                ));
            } else if self.failed >= 2 {
                self.stopped_reason = Some("two mesh rounds failed".to_string());
            }
        }
        if self.stopped_reason.is_some() {
            self.enabled = false;
        }
        self.stopped_reason.clone()
    }

    /// JSON for the snapshot and the tick replies.
    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "budget_ms": self.budget_ms,
            "shards": self.shards,
            "wait_secs": self.wait_secs,
            "stopped_reason": self.stopped_reason,
            "rounds": self.rounds,
            "ok": self.ok,
            "failed": self.failed,
            "overruns": self.overruns,
            "last_wall_ms": self.last_wall_ms,
            "mean_wall_ms": self.mean_wall_ms(),
            "ticks_per_sec": self.ticks_per_sec(),
        })
    }
}

/// One prepared mesh tick: everything the hub round needs, no borrow of the lab.
#[derive(Debug, Clone)]
pub struct MeshRound {
    pub hub: String,
    pub slabs: Vec<forward::PopulationSlab>,
    pub external: Vec<f32>,
    pub spikes: Vec<f32>,
    /// Local `W * spikes` - the fallback fill and the comparison reference.
    pub local_currents: Vec<f32>,
    pub shards: usize,
    pub wait_secs: u64,
    pub tick0: u64,
}

/// Result of one hub round, ready to apply under the lock.
#[derive(Debug, Clone)]
pub struct MeshOutcome {
    pub tick0: u64,
    pub external: Vec<f32>,
    pub wall_ms: f64,
    pub ok: bool,
    pub max_err_model: f64,
    pub peers: Vec<u64>,
    /// `W * spikes` with the mesh partials where a peer returned them.
    pub assembled: Vec<f32>,
    pub local_err: f32,
    pub error: Option<String>,
}

impl MeshOutcome {
    /// An outcome for a round that never ran (join error, panic).
    pub fn failed(error: String) -> Self {
        Self {
            tick0: 0,
            external: Vec::new(),
            wall_ms: 0.0,
            ok: false,
            max_err_model: 0.0,
            peers: Vec::new(),
            assembled: Vec::new(),
            local_err: 0.0,
            error: Some(error),
        }
    }
}

impl MeshRound {
    /// Run the hub round. Blocking I/O: call it outside the lab lock (the API
    /// wraps it in `spawn_blocking`).
    pub fn run(self) -> MeshOutcome {
        let started = Instant::now();
        let result = self.round();
        let wall_ms = started.elapsed().as_secs_f64() * 1000.0;
        match result {
            Ok(report) => {
                let mut assembled = self.local_currents.clone();
                for p in &report.populations {
                    for (i, v) in p.partial.iter().take(p.rows).enumerate() {
                        assembled[p.offset + i] = *v;
                    }
                }
                let local_err = fruttyfly_core::max_abs_diff(&assembled, &self.local_currents);
                let complete = report.complete();
                MeshOutcome {
                    tick0: self.tick0,
                    external: self.external,
                    wall_ms,
                    ok: complete,
                    max_err_model: report.max_err_model(),
                    peers: report.peers(),
                    assembled,
                    local_err,
                    error: if complete {
                        None
                    } else {
                        Some("population groups incomplete".to_string())
                    },
                }
            }
            Err(e) => MeshOutcome {
                tick0: self.tick0,
                external: self.external,
                wall_ms,
                ok: false,
                max_err_model: 0.0,
                peers: Vec::new(),
                assembled: self.local_currents,
                local_err: 0.0,
                error: Some(e),
            },
        }
    }

    fn round(&self) -> Result<forward::ForwardReport, String> {
        let client = HubClient::new(UreqTransport::with_timeout(
            self.hub.clone(),
            Duration::from_secs(5),
        ));
        let mesh = client.mesh()?;
        if mesh.ready_alive() == 0 {
            return Err("no ready peer alive".to_string());
        }
        forward::distributed_forward(
            &client,
            &self.slabs,
            &self.spikes,
            self.shards,
            self.wait_secs,
        )
    }
}

/// What `mesh_prepare` decided.
pub enum MeshTick {
    /// No hub round: a local tick already ran (mesh off/stopped/unready).
    Local(Value),
    /// Run this round outside the lock, then `mesh_apply` the outcome.
    Round(MeshRound),
}

/// Everything the lab owns.
#[derive(Debug)]
pub struct LabState {
    pub organism: Organism,
    pub console: VecDeque<ConsoleLine>,
    pub last: Option<TickReport>,
    pub hub: String,
    pub seed: u64,
    /// When set, every `/api/*` call must carry it (header or `?token=`).
    pub token: Option<String>,
    /// Built wasm brain served to the page (missing file = server brain only).
    pub wasm_path: String,
    /// Autonomous life rate in ticks per second (0 = manual only).
    pub auto_ticks_per_sec: u32,
    /// Where the lab keeps the fly between restarts.
    pub checkpoint_path: String,
    /// Mesh-brain experiment (MB-3): off by default, budgeted, latched off.
    pub mesh: MeshBrain,
    seq: u64,
    events: broadcast::Sender<ConsoleLine>,
}

/// Handle shared by the axum handlers.
pub type SharedLab = Arc<Mutex<LabState>>;

impl LabState {
    /// Fresh fly for `seed`.
    pub fn new(seed: u64) -> Self {
        let (events, _) = broadcast::channel(EVENT_CAP);
        let mut state = Self {
            organism: Organism::new(seed),
            console: VecDeque::with_capacity(CONSOLE_CAP),
            last: None,
            hub: fruttyfly_hub::DEFAULT_HUB.to_string(),
            seed,
            token: None,
            wasm_path: "web/fruttyfly_wasm.wasm".to_string(),
            auto_ticks_per_sec: 0,
            checkpoint_path: "target/lab-fly-checkpoint.json".to_string(),
            mesh: MeshBrain::default(),
            seq: 0,
            events,
        };
        state.log(
            "boot",
            format!("fruttyfly seed {seed} - digital fly online"),
        );
        state
    }

    /// Shared handle for the router.
    pub fn shared(seed: u64) -> SharedLab {
        Arc::new(Mutex::new(Self::new(seed)))
    }

    /// Lock helper that turns a poisoned mutex into a plain message.
    pub fn lock(lab: &SharedLab) -> Result<MutexGuard<'_, LabState>, String> {
        lab.lock().map_err(|_| "lab state poisoned".to_string())
    }

    /// Append a console line (ring-buffered) and push it to SSE subscribers.
    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.seq += 1;
        let line = ConsoleLine {
            seq: self.seq,
            tick: self.organism.tick,
            level,
            msg: msg.into(),
        };
        let _ = self.events.send(line.clone());
        self.console.push_back(line);
        while self.console.len() > CONSOLE_CAP {
            self.console.pop_front();
        }
    }

    /// New SSE subscriber for console events.
    pub fn subscribe(&self) -> broadcast::Receiver<ConsoleLine> {
        self.events.subscribe()
    }

    /// Advance `n` ticks, logging what the fly did and learned.
    pub fn tick(&mut self, n: usize) -> Vec<TickReport> {
        let n = n.min(MAX_TICKS_PER_CALL);
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let r = self.organism.tick();
            self.log_tick(&r);
            self.last = Some(r.clone());
            out.push(r);
        }
        out
    }

    fn log_tick(&mut self, r: &TickReport) {
        if r.reward > 0.0 {
            self.log(
                "meal",
                format!(
                    "meal +{:.3} at ({:.2}, {:.2}) - dopamine {:+.3}",
                    r.reward, r.x, r.y, r.dopamine
                ),
            );
        }
        if r.tick.is_multiple_of(20) {
            let w = &self.organism.brain.kc_mbon;
            let mean = w.iter().sum::<f32>() / w.len().max(1) as f32;
            self.log(
                "tick",
                format!(
                    "t{} kc {}/64 spikes {} dopamine {:+.3} afford {} w~{:.2}",
                    r.tick,
                    r.kc_active,
                    r.spikes,
                    r.dopamine,
                    r.affordance.as_str(),
                    mean
                ),
            );
        }
    }

    /// Run one training episode.
    pub fn train(&mut self, ticks: u64) -> Value {
        let ep = self
            .organism
            .train_episode(ticks.min(MAX_TICKS_PER_CALL as u64));
        self.log(
            "train",
            format!(
                "episode {} ticks: reward +{:.3}, meals {}, best {}",
                ep.ticks,
                ep.reward,
                ep.meals,
                ep.best_affordance.as_str()
            ),
        );
        serde_json::to_value(ep).unwrap_or(Value::Null)
    }

    /// External sugar pulse (no world meal): dopamine + policy reinforcement.
    pub fn stimulus(&mut self, reward: f32) -> Value {
        let dopamine = self.organism.apply_reward(reward);
        self.log(
            "stim",
            format!(
                "sugar {reward:+.2} -> dopamine {dopamine:+.3}, reinforced {}",
                self.organism.current_affordance.as_str()
            ),
        );
        json!({ "ok": true, "dopamine": dopamine })
    }

    /// Force the current affordance and optionally reinforce its arm.
    pub fn set_affordance(&mut self, a: Affordance, reward: Option<f32>) -> Value {
        self.organism.current_affordance = a;
        if let Some(r) = reward {
            self.organism.policy.reinforce(a, r);
        }
        self.log(
            "afford",
            format!(
                "affordance {} selected{}",
                a.as_str(),
                reward
                    .map(|r| format!(" (reward {r:+.2})"))
                    .unwrap_or_default()
            ),
        );
        json!({
            "ok": true,
            "affordance": a.as_str(),
            "value": self.organism.policy.value(a),
            "count": self.organism.policy.count(a),
        })
    }

    /// Set the autonomous life rate (0 stops it); capped at 200 ticks/s.
    pub fn set_auto(&mut self, ticks_per_sec: u32) -> Value {
        self.auto_ticks_per_sec = ticks_per_sec.min(200);
        self.log(
            "auto",
            if self.auto_ticks_per_sec == 0 {
                "auto life off".to_string()
            } else {
                format!("auto life {} ticks/s", self.auto_ticks_per_sec)
            },
        );
        json!({ "ok": true, "auto_ticks_per_sec": self.auto_ticks_per_sec })
    }

    /// Freeze or unfreeze plasticity. The policy keeps choosing; only the
    /// three-factor weight update is gated (mirrors the checkpoint flag).
    pub fn set_learning(&mut self, enabled: bool) -> Value {
        self.organism.learning_enabled = enabled;
        self.log(
            "learn",
            if enabled {
                "learning on".to_string()
            } else {
                "learning frozen - weights stop changing".to_string()
            },
        );
        json!({ "ok": true, "enabled": enabled })
    }

    /// Update the mesh-brain knobs; enabling clears the stop latch and the
    /// strikes that tripped it.
    pub fn mesh_toggle(
        &mut self,
        enabled: Option<bool>,
        budget_ms: Option<u64>,
        shards: Option<usize>,
        wait_secs: Option<u64>,
    ) -> Value {
        if let Some(e) = enabled {
            self.mesh.enabled = e;
            if e {
                self.mesh.stopped_reason = None;
                self.mesh.overruns = 0;
                self.mesh.failed = 0;
            }
        }
        if let Some(b) = budget_ms {
            self.mesh.budget_ms = b.max(1);
        }
        if let Some(s) = shards {
            self.mesh.shards = s.max(1);
        }
        if let Some(w) = wait_secs {
            self.mesh.wait_secs = w.max(1);
        }
        self.log(
            "mesh",
            format!(
                "mesh brain {} - budget {} ms, {} shard(s), wait {} s",
                if self.mesh.enabled { "on" } else { "off" },
                self.mesh.budget_ms,
                self.mesh.shards,
                self.mesh.wait_secs
            ),
        );
        json!({ "ok": true, "mesh": self.mesh.to_json() })
    }

    /// First half of a mesh tick (under the lock).
    ///
    /// Falls back to a plain local tick when the mesh brain is off or latched
    /// off; otherwise pauses auto life and prepares the population slabs of
    /// the live brain for [`MeshRound::run`].
    pub fn mesh_prepare(&mut self) -> MeshTick {
        let reason = if let Some(r) = &self.mesh.stopped_reason {
            Some(format!("mesh stopped: {r}"))
        } else if !self.mesh.enabled {
            Some("mesh brain off".to_string())
        } else {
            None
        };
        if let Some(reason) = reason {
            let reports = self.tick(1);
            return MeshTick::Local(
                json!({ "ok": true, "mode": "local", "reason": reason, "tick": reports.last() }),
            );
        }
        if self.auto_ticks_per_sec > 0 {
            self.auto_ticks_per_sec = 0;
            self.log("mesh", "auto life paused for the mesh tick");
        }
        let (external, spikes) = self.organism.prepare_mesh_tick();
        let dim = fruttyfly_core::circuits::TOTAL;
        let w = self.organism.brain.propagate_matrix();
        let local_currents = fruttyfly_core::dense_matvec(&w, dim, dim, &spikes);
        let ranges = self.organism.brain.groups.population_ranges();
        let slabs: Vec<_> = forward::slabs_from_matrix(&w, dim, &ranges)
            .into_iter()
            .filter(|s| s.rows >= 2)
            .collect();
        MeshTick::Round(MeshRound {
            hub: self.hub.clone(),
            slabs,
            external,
            spikes,
            local_currents,
            shards: self.mesh.shards,
            wait_secs: self.mesh.wait_secs,
            tick0: self.organism.tick,
        })
    }

    /// Second half of a mesh tick (under the lock): count the round, enforce
    /// the stop rule, apply the assembled currents or fall back locally.
    pub fn mesh_apply(&mut self, outcome: MeshOutcome) -> Value {
        let stop = self.mesh.note_round(outcome.wall_ms, outcome.ok);
        if !outcome.ok {
            let error = outcome
                .error
                .unwrap_or_else(|| "mesh round failed".to_string());
            self.log("mesh", format!("mesh round failed: {error} - local tick"));
            let reports = self.tick(1);
            return json!({
                "ok": true, "mode": "local", "reason": "mesh round failed",
                "error": error, "mesh": self.mesh.to_json(), "stop_reason": stop,
                "tick": reports.last(),
            });
        }
        if self.organism.tick != outcome.tick0 {
            self.log(
                "mesh",
                format!(
                    "mesh round stale (snapshot t{}, fly t{}) - discarded",
                    outcome.tick0, self.organism.tick
                ),
            );
            return json!({ "ok": true, "mode": "stale", "mesh": self.mesh.to_json(), "stop_reason": stop });
        }
        let mut currents = outcome.assembled;
        for (c, e) in currents.iter_mut().zip(&outcome.external) {
            *c += e;
        }
        let report = self.organism.complete_mesh_tick(currents);
        self.log_tick(&report);
        self.last = Some(report.clone());
        self.log(
            "mesh",
            format!(
                "mesh tick t{} {:.0} ms ({:.3} ticks/s, budget {} ms) peers {:?} max_err {:.3e} local_err {:.3e}",
                report.tick,
                outcome.wall_ms,
                self.mesh.ticks_per_sec(),
                self.mesh.budget_ms,
                outcome.peers,
                outcome.max_err_model,
                outcome.local_err
            ),
        );
        json!({
            "ok": true, "mode": "mesh", "tick": report, "mesh": self.mesh.to_json(),
            "stop_reason": stop, "local_err": outcome.local_err,
        })
    }

    /// Record a sandbox terminal run: log it and teach the affordance policy.
    pub fn terminal_result(&mut self, cmd: &str, ok: bool, tail: &str) -> Value {
        self.log(
            "term",
            format!("sandbox `{cmd}` -> {}", if ok { "ok" } else { "failed" }),
        );
        for line in tail.lines().take(8) {
            self.log("term", line.to_string());
        }
        // The terminal is the console-log affordance in the real world: a
        // green sandbox run pays, a red one costs.
        let reward = if ok { 0.5 } else { -0.25 };
        self.organism
            .policy
            .reinforce(Affordance::ConsoleLog, reward);
        json!({ "ok": ok, "cmd": cmd, "tail": tail, "reward": reward, "reinforced": "console-log" })
    }

    /// Save the fly (full v2 state) to the checkpoint path.
    pub fn save_checkpoint(&mut self) -> Value {
        let path = std::path::Path::new(&self.checkpoint_path);
        match self.organism.save(path) {
            Ok(()) => {
                self.log(
                    "save",
                    format!(
                        "checkpoint saved to {} (t{})",
                        self.checkpoint_path, self.organism.tick
                    ),
                );
                json!({ "ok": true, "action": "save", "path": self.checkpoint_path, "tick": self.organism.tick })
            }
            Err(e) => {
                self.log("save", format!("checkpoint save failed: {e}"));
                json!({ "ok": false, "action": "save", "error": e.to_string() })
            }
        }
    }

    /// Restore the fly from the checkpoint path.
    pub fn load_checkpoint(&mut self) -> Value {
        match Organism::load(std::path::Path::new(&self.checkpoint_path)) {
            Ok(org) => {
                self.seed = org.seed;
                self.organism = org;
                self.last = None;
                self.log(
                    "load",
                    format!(
                        "checkpoint loaded from {} (t{})",
                        self.checkpoint_path, self.organism.tick
                    ),
                );
                json!({ "ok": true, "action": "load", "path": self.checkpoint_path, "tick": self.organism.tick })
            }
            Err(e) => {
                self.log("load", format!("checkpoint load failed: {e}"));
                json!({ "ok": false, "action": "load", "error": e })
            }
        }
    }

    /// The fly's full v2 state as JSON (for transfer between sessions).
    pub fn checkpoint_json(&self) -> Value {
        match serde_json::to_value(self.organism.checkpoint()) {
            Ok(cp) => json!({
                "ok": true,
                "seed": self.organism.seed,
                "tick": self.organism.tick,
                "checkpoint": cp,
            }),
            Err(e) => json!({ "ok": false, "error": e.to_string() }),
        }
    }

    /// Restore the fly from a pasted checkpoint (validated by `Organism::restore`).
    pub fn import_checkpoint(&mut self, cp: Checkpoint) -> Value {
        match Organism::restore(&cp) {
            Ok(org) => {
                self.seed = org.seed;
                self.organism = org;
                self.last = None;
                self.log(
                    "load",
                    format!(
                        "checkpoint imported (seed {}, t{})",
                        self.seed, self.organism.tick
                    ),
                );
                json!({ "ok": true, "seed": self.seed, "tick": self.organism.tick })
            }
            Err(e) => {
                self.log("load", format!("checkpoint import failed: {e}"));
                json!({ "ok": false, "error": e })
            }
        }
    }

    /// Compact spike raster: per step, the indices of the neurons that spiked.
    pub fn raster_json(&self, limit: usize) -> Value {
        let brain = &self.organism.brain;
        let raster = &brain.raster;
        let keep = limit.clamp(1, raster.capacity());
        let all: Vec<&[bool]> = raster.rows().collect();
        let start = all.len().saturating_sub(keep);
        let rows: Vec<Vec<usize>> = all[start..]
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .filter(|(_, s)| **s)
                    .map(|(i, _)| i)
                    .collect()
            })
            .collect();
        let g = &brain.groups;
        json!({
            "ok": true,
            "neurons": fruttyfly_core::circuits::TOTAL,
            "steps": rows.len(),
            "rows": rows,
            "groups": [
                { "name": "sensory", "start": g.sensory, "count": fruttyfly_core::circuits::SENSORY },
                { "name": "kenyon", "start": g.kenyon, "count": fruttyfly_core::circuits::KENYON },
                { "name": "mbon", "start": g.mbon, "count": fruttyfly_core::circuits::MBON },
                { "name": "dan", "start": g.dan, "count": fruttyfly_core::circuits::DAN },
                { "name": "apl", "start": g.apl, "count": fruttyfly_core::circuits::APL },
                { "name": "heading", "start": g.heading, "count": fruttyfly_core::circuits::HEADING },
                { "name": "motor", "start": g.motor, "count": fruttyfly_core::circuits::MOTOR },
            ],
        })
    }

    /// Restart with a seed.
    pub fn reset(&mut self, seed: u64) {
        self.seed = seed;
        self.organism = Organism::new(seed);
        self.console.clear();
        self.last = None;
        self.seq = 0;
        self.log("reset", format!("reset - seed {seed}"));
    }

    /// Full snapshot for the page.
    pub fn snapshot(&self) -> Value {
        let o = &self.organism;
        let weights = &o.brain.kc_mbon;
        let w_min = weights.iter().copied().fold(f32::INFINITY, f32::min);
        let w_max = weights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let w_mean = weights.iter().sum::<f32>() / weights.len().max(1) as f32;
        let probs = o.policy.probs();
        let policy: Vec<Value> = Affordance::ALL
            .iter()
            .enumerate()
            .map(|(i, a)| {
                json!({
                    "affordance": a.as_str(),
                    "value": o.policy.value(*a),
                    "count": o.policy.count(*a),
                    "prob": probs.get(i).copied().unwrap_or(0.0),
                })
            })
            .collect();
        json!({
            "ok": true,
            "seed": self.seed,
            "hub": self.hub,
            "auto_ticks_per_sec": self.auto_ticks_per_sec,
            "mesh": self.mesh.to_json(),
            "tick": o.tick,
            "fly": { "x": o.body.x, "y": o.body.y, "heading": o.body.heading, "energy": o.body.energy },
            "brain": {
                "neurons": fruttyfly_core::circuits::TOTAL,
                "edges": o.brain.net.edge_count(),
                "plastic": o.brain.plastic.len(),
                "kc_active": self.last.as_ref().map(|r| r.kc_active).unwrap_or(0),
                "spikes": self.last.as_ref().map(|r| r.spikes).unwrap_or(0),
                "mbon": self.last.as_ref().map(|r| r.mbon.clone()).unwrap_or_default(),
            },
            "learning": {
                "dopamine": o.brain.dopamine,
                "enabled": o.learning_enabled,
                "compartments_active": o.dopamine_compartments.iter().filter(|v| **v != 0.0).count(),
                "kc_mbon_min": if w_min.is_finite() { w_min } else { 0.0 },
                "kc_mbon_max": if w_max.is_finite() { w_max } else { 0.0 },
                "kc_mbon_mean": w_mean,
            },
            "policy": { "epsilon": o.policy.epsilon(), "arms": policy },
            "stats": {
                "total_reward": o.stats.total_reward,
                "meals": o.stats.meals,
                "ticks": o.stats.ticks,
                "spikes": o.stats.spikes,
                "mean_window": o.stats.mean_window(),
                "curve": o.stats.learning_curve(24),
            },
            "world": {
                "food": o.world.food.iter().map(|f| json!({
                    "x": f.x, "y": f.y, "amount": f.amount, "odor": f.odor
                })).collect::<Vec<_>>(),
            },
            "last": self.last,
        })
    }

    /// Console lines with `seq > since`.
    pub fn console_since(&self, since: u64) -> Value {
        let lines: Vec<Value> = self
            .console
            .iter()
            .filter(|l| l.seq > since)
            .map(ConsoleLine::to_json)
            .collect();
        json!({ "ok": true, "lines": lines, "next": self.seq })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_advances_and_logs() {
        let mut lab = LabState::new(3);
        let reports = lab.tick(25);
        assert_eq!(reports.len(), 25);
        assert_eq!(lab.organism.tick, 25);
        assert!(lab.console.len() > 1);
        assert!(lab.last.is_some());
    }

    #[test]
    fn tick_is_capped_per_call() {
        let mut lab = LabState::new(3);
        let reports = lab.tick(MAX_TICKS_PER_CALL + 500);
        assert_eq!(reports.len(), MAX_TICKS_PER_CALL);
    }

    #[test]
    fn console_is_a_bounded_ring() {
        let mut lab = LabState::new(3);
        for _ in 0..(CONSOLE_CAP * 2) {
            lab.log("test", "line");
        }
        assert_eq!(lab.console.len(), CONSOLE_CAP);
    }

    #[test]
    fn console_since_filters_and_reports_cursor() {
        let mut lab = LabState::new(3);
        let first = lab.console_since(0);
        let cursor = first["next"].as_u64().unwrap();
        assert!(!first["lines"].as_array().unwrap().is_empty());
        lab.log("test", "new line");
        let second = lab.console_since(cursor);
        let lines = second["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["msg"], "new line");
    }

    #[test]
    fn snapshot_has_every_panel() {
        let mut lab = LabState::new(5);
        lab.tick(30);
        let s = lab.snapshot();
        for key in [
            "fly", "brain", "learning", "policy", "stats", "world", "last",
        ] {
            assert!(s.get(key).is_some(), "missing {key}");
        }
        assert_eq!(
            s["policy"]["arms"].as_array().unwrap().len(),
            Affordance::ALL.len()
        );
        assert_eq!(s["stats"]["curve"].as_array().unwrap().len(), 24);
    }

    #[test]
    fn reset_starts_a_new_fly() {
        let mut lab = LabState::new(5);
        lab.tick(10);
        lab.reset(6);
        assert_eq!(lab.organism.tick, 0);
        assert_eq!(lab.seed, 6);
        assert_eq!(lab.console.len(), 1);
    }

    #[test]
    fn stimulus_reinforces_without_a_world_meal() {
        let mut lab = LabState::new(5);
        let v = lab.stimulus(0.5);
        assert!(v["dopamine"].as_f64().unwrap() > 0.0);
        assert_eq!(lab.organism.stats.meals, 0);
    }

    #[test]
    fn auto_rate_is_capped_and_in_the_snapshot() {
        let mut lab = LabState::new(3);
        let v = lab.set_auto(500);
        assert_eq!(v["auto_ticks_per_sec"], 200);
        assert_eq!(lab.snapshot()["auto_ticks_per_sec"], 200);
        lab.set_auto(0);
        assert_eq!(lab.snapshot()["auto_ticks_per_sec"], 0);
    }

    #[test]
    fn terminal_result_logs_and_reinforces() {
        let mut lab = LabState::new(3);
        let before = lab.organism.policy.count(Affordance::ConsoleLog);
        let v = lab.terminal_result("cargo-version", true, "cargo 1.100.0");
        assert_eq!(v["ok"], true);
        assert_eq!(
            lab.organism.policy.count(Affordance::ConsoleLog),
            before + 1
        );
        assert!(lab.console.iter().any(|l| l.msg.contains("cargo-version")));
    }

    #[test]
    fn checkpoint_roundtrip_restores_the_fly() {
        let mut lab = LabState::new(5);
        lab.checkpoint_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/lab-checkpoint-test.json")
            .to_string_lossy()
            .to_string();
        lab.tick(30);
        let saved = lab.save_checkpoint();
        assert_eq!(saved["ok"], true);
        let tick = lab.organism.tick;
        lab.tick(40);
        assert_eq!(lab.organism.tick, tick + 40);
        let loaded = lab.load_checkpoint();
        assert_eq!(loaded["ok"], true);
        assert_eq!(lab.organism.tick, tick);
        let _ = std::fs::remove_file(&lab.checkpoint_path);
    }

    #[tokio::test]
    async fn log_broadcasts_to_subscribers() {
        let mut lab = LabState::new(3);
        let mut rx = lab.subscribe();
        lab.log("test", "hello sse");
        let line = rx.recv().await.unwrap();
        assert_eq!(line.msg, "hello sse");
        assert_eq!(line.level, "test");
    }

    #[test]
    fn raster_json_is_compact_and_bounded() {
        let mut lab = LabState::new(5);
        lab.tick(30);
        let v = lab.raster_json(10);
        assert_eq!(v["neurons"], fruttyfly_core::circuits::TOTAL);
        assert!(v["steps"].as_u64().unwrap() <= 10);
        assert_eq!(
            v["rows"].as_array().unwrap().len(),
            v["steps"].as_u64().unwrap() as usize
        );
        assert_eq!(v["groups"].as_array().unwrap().len(), 7);
    }

    #[test]
    fn set_affordance_forces_and_reinforces() {
        let mut lab = LabState::new(5);
        let v = lab.set_affordance(Affordance::VisionFeed, Some(0.5));
        assert_eq!(v["affordance"], "vision-feed");
        assert_eq!(lab.organism.current_affordance, Affordance::VisionFeed);
        assert_eq!(lab.organism.policy.count(Affordance::VisionFeed), 1);
        let v2 = lab.set_affordance(Affordance::Checkpoint, None);
        assert_eq!(v2["count"], 0);
    }

    #[test]
    fn mesh_brain_is_off_by_default_and_toggles() {
        let mut lab = LabState::new(3);
        assert!(!lab.mesh.enabled);
        let v = lab.mesh_toggle(Some(true), Some(5_000), Some(4), Some(10));
        assert_eq!(v["mesh"]["enabled"], true);
        assert_eq!(lab.mesh.budget_ms, 5_000);
        assert_eq!(lab.mesh.shards, 4);
        assert_eq!(lab.mesh.wait_secs, 10);
        assert_eq!(lab.snapshot()["mesh"]["enabled"], true);
    }

    #[test]
    fn mesh_prepare_is_local_when_disabled() {
        let mut lab = LabState::new(3);
        let before = lab.organism.tick;
        match lab.mesh_prepare() {
            MeshTick::Local(v) => {
                assert_eq!(v["mode"], "local");
                assert_eq!(v["reason"], "mesh brain off");
            }
            MeshTick::Round(_) => panic!("mesh round while disabled"),
        }
        assert_eq!(lab.organism.tick, before + 1);
    }

    #[test]
    fn mesh_prepare_pauses_auto_and_ships_slabs() {
        let mut lab = LabState::new(3);
        lab.mesh_toggle(Some(true), None, None, None);
        lab.set_auto(120);
        let round = match lab.mesh_prepare() {
            MeshTick::Round(r) => r,
            _ => panic!("expected a round"),
        };
        assert_eq!(lab.auto_ticks_per_sec, 0, "auto life must pause");
        assert_eq!(round.tick0, lab.organism.tick);
        assert!(round.slabs.len() >= 6, "one slab per multi-row population");
        assert!(round.slabs.iter().all(|s| s.rows >= 2));
        let dim = fruttyfly_core::circuits::TOTAL;
        assert_eq!(round.spikes.len(), dim);
        assert_eq!(round.external.len(), dim);
        assert_eq!(round.local_currents.len(), dim);
    }

    #[test]
    fn mesh_apply_runs_the_mesh_tick() {
        let mut lab = LabState::new(7);
        lab.mesh_toggle(Some(true), None, None, None);
        let round = match lab.mesh_prepare() {
            MeshTick::Round(r) => r,
            _ => panic!("expected a round"),
        };
        // Simulate a perfect mesh: the local currents come back unchanged.
        let outcome = MeshOutcome {
            tick0: round.tick0,
            external: round.external.clone(),
            wall_ms: 12.0,
            ok: true,
            max_err_model: 1e-7,
            peers: vec![39],
            assembled: round.local_currents.clone(),
            local_err: 0.0,
            error: None,
        };
        let before = lab.organism.tick;
        let v = lab.mesh_apply(outcome);
        assert_eq!(v["mode"], "mesh");
        assert_eq!(lab.organism.tick, before + 1);
        assert_eq!(lab.mesh.rounds, 1);
        assert_eq!(lab.mesh.ok, 1);
        assert_eq!(lab.mesh.ticks_per_sec(), 1000.0 / 12.0);
    }

    #[test]
    fn mesh_apply_discards_a_stale_round() {
        let mut lab = LabState::new(7);
        lab.mesh_toggle(Some(true), None, None, None);
        let round = match lab.mesh_prepare() {
            MeshTick::Round(r) => r,
            _ => panic!("expected a round"),
        };
        lab.tick(1); // the fly moved after the snapshot
        let outcome = MeshOutcome {
            tick0: round.tick0,
            external: round.external.clone(),
            wall_ms: 12.0,
            ok: true,
            max_err_model: 0.0,
            peers: vec![],
            assembled: round.local_currents.clone(),
            local_err: 0.0,
            error: None,
        };
        let now = lab.organism.tick;
        let v = lab.mesh_apply(outcome);
        assert_eq!(v["mode"], "stale");
        assert_eq!(lab.organism.tick, now, "stale currents must not advance");
    }

    #[test]
    fn mesh_apply_falls_back_locally_on_failure() {
        let mut lab = LabState::new(7);
        lab.mesh_toggle(Some(true), None, None, None);
        let before = lab.organism.tick;
        let v = lab.mesh_apply(MeshOutcome::failed("hub down".into()));
        assert_eq!(v["mode"], "local");
        assert_eq!(lab.organism.tick, before + 1);
    }

    #[test]
    fn mesh_stops_after_two_budget_overruns() {
        let mut m = MeshBrain {
            enabled: true,
            budget_ms: 1_000,
            ..MeshBrain::default()
        };
        assert_eq!(m.note_round(1_500.0, true), None);
        assert!(m.enabled, "one overrun is a strike, not a stop");
        assert_eq!(
            m.note_round(2_000.0, true),
            Some("latency budget 1000 ms exceeded twice".to_string())
        );
        assert!(!m.enabled);
    }

    #[test]
    fn mesh_stops_after_two_failed_rounds() {
        let mut m = MeshBrain {
            enabled: true,
            ..MeshBrain::default()
        };
        assert_eq!(m.note_round(10.0, false), None);
        assert!(m.note_round(10.0, false).is_some());
        assert!(!m.enabled);
        assert!(m.stopped_reason.unwrap().contains("failed"));
    }

    #[test]
    fn mesh_prepare_is_local_after_the_stop_latch() {
        let mut lab = LabState::new(3);
        lab.mesh_toggle(Some(true), None, None, None);
        lab.mesh.stopped_reason = Some("latency budget 1000 ms exceeded twice".to_string());
        lab.mesh.enabled = false;
        match lab.mesh_prepare() {
            MeshTick::Local(v) => assert!(v["reason"].as_str().unwrap().contains("stopped")),
            MeshTick::Round(_) => panic!("round after the stop latch"),
        }
    }
}
