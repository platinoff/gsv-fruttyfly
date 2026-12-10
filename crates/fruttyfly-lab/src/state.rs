//! Shared lab state: one fly, a console ring, and the JSON the page polls.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use fruttyfly_core::{Affordance, Organism, TickReport};
use serde_json::{json, Value};

/// Console lines kept in memory.
pub const CONSOLE_CAP: usize = 400;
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
    fn to_json(&self) -> Value {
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
    seq: u64,
}

/// Handle shared by the axum handlers.
pub type SharedLab = Arc<Mutex<LabState>>;

impl LabState {
    /// Fresh fly for `seed`.
    pub fn new(seed: u64) -> Self {
        let mut state = Self {
            organism: Organism::new(seed),
            console: VecDeque::with_capacity(CONSOLE_CAP),
            last: None,
            hub: fruttyfly_hub::DEFAULT_HUB.to_string(),
            seed,
            seq: 0,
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

    /// Append a console line (ring-buffered).
    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.seq += 1;
        self.console.push_back(ConsoleLine {
            seq: self.seq,
            tick: self.organism.tick,
            level,
            msg: msg.into(),
        });
        while self.console.len() > CONSOLE_CAP {
            self.console.pop_front();
        }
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
}
