//! Shared lab state: one fly, a console ring, and the JSON the page polls.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use fruttyfly_core::{Affordance, Organism, TickReport};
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
}
