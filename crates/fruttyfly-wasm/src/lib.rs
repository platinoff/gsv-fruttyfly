//! Raw-ABI wasm brain for the browser lab.
//!
//! Deliberately no `wasm-bindgen`: the ABI is plain `extern "C"` exports over
//! linear memory, so the JS glue is a dozen lines and the Rust side stays
//! dependency-free beyond the core. Build with `cargo xtask wasm`.
//!
//! ABI:
//! - `ff_init(seed: u32)` - create a fly;
//! - `ff_step(steps: u32) -> f32` - advance, return the last tick reward
//!   (`-1` before init);
//! - `ff_state_json() -> *const u8` - pointer to the UTF-8 snapshot;
//! - `ff_state_len() -> u32` - snapshot length.
//!
//! The pointer stays valid until the next `ff_state_json` call.

#![deny(unsafe_code)]

use std::cell::RefCell;

use fruttyfly_core::{Affordance, Organism};
use serde_json::json;

thread_local! {
    static FLY: RefCell<Option<Organism>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Create the fly for a seed (idempotent reset).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ff_init(seed: u32) {
    FLY.with(|f| *f.borrow_mut() = Some(Organism::new(seed as u64)));
}

/// Advance `steps` ticks; returns the last reward, or `-1` before init.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ff_step(steps: u32) -> f32 {
    FLY.with(|f| {
        let mut slot = f.borrow_mut();
        let Some(org) = slot.as_mut() else {
            return -1.0;
        };
        let mut last = 0.0;
        for _ in 0..steps.min(10_000) {
            last = org.tick().reward;
        }
        last
    })
}

/// Train one episode of `ticks`; returns the episode reward, or `-1` before init.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ff_train(ticks: u32) -> f32 {
    FLY.with(|f| {
        let mut slot = f.borrow_mut();
        let Some(org) = slot.as_mut() else {
            return -1.0;
        };
        org.train_episode(ticks.min(10_000) as u64).reward
    })
}

fn state_json_string() -> String {
    FLY.with(|f| {
        let slot = f.borrow();
        let Some(org) = slot.as_ref() else {
            return json!({ "ok": false, "error": "fly not initialised" }).to_string();
        };
        let weights = &org.brain.kc_mbon;
        let mean = weights.iter().sum::<f32>() / weights.len().max(1) as f32;
        json!({
            "ok": true,
            "tick": org.tick,
            "x": org.body.x,
            "y": org.body.y,
            "heading": org.body.heading,
            "energy": org.body.energy,
            "total_reward": org.stats.total_reward,
            "meals": org.stats.meals,
            "kc_mbon_mean": mean,
            "affordance": org.current_affordance.as_str(),
            "policy": Affordance::ALL.iter().map(|a| json!({
                "affordance": a.as_str(),
                "value": org.policy.value(*a),
                "count": org.policy.count(*a),
            })).collect::<Vec<_>>(),
        })
        .to_string()
    })
}

/// Pointer to the current UTF-8 snapshot (valid until the next call).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ff_state_json() -> *const u8 {
    let text = state_json_string();
    OUT.with(|o| {
        let mut buf = o.borrow_mut();
        *buf = text.into_bytes();
        buf.as_ptr()
    })
}

/// Snapshot length in bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ff_state_len() -> u32 {
    OUT.with(|o| o.borrow().len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_before_init_is_minus_one() {
        assert_eq!(ff_step(1), -1.0);
    }

    #[test]
    fn init_then_step_advances_the_fly() {
        ff_init(3);
        let _ = ff_step(50);
        let v: serde_json::Value = serde_json::from_str(&state_json_string()).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["tick"], 50);
    }

    #[test]
    fn train_before_init_is_minus_one() {
        assert_eq!(ff_train(10), -1.0);
    }

    #[test]
    fn train_runs_an_episode() {
        ff_init(11);
        let reward = ff_train(50);
        assert!(reward >= 0.0, "reward={reward}");
        let v: serde_json::Value = serde_json::from_str(&state_json_string()).unwrap();
        assert_eq!(v["tick"], 50);
    }

    #[test]
    fn state_export_fills_the_buffer() {
        ff_init(5);
        let _ = ff_step(10);
        let _ptr = ff_state_json();
        let len = ff_state_len() as usize;
        assert!(len > 0);
        assert_eq!(len, state_json_string().len());
    }

    #[test]
    fn uninitialised_state_is_an_error_object() {
        // Fresh thread-local in this test thread.
        let v: serde_json::Value = serde_json::from_str(&state_json_string()).unwrap();
        assert_eq!(v["ok"], false);
    }

    #[test]
    fn state_json_carries_policy_and_affordance() {
        ff_init(9);
        let _ = ff_step(20);
        let v: serde_json::Value = serde_json::from_str(&state_json_string()).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["tick"], 20);
        assert!(v["affordance"].is_string());
        assert!(v["kc_mbon_mean"].is_number());
        assert_eq!(v["policy"].as_array().unwrap().len(), Affordance::ALL.len());
        assert!(v["policy"][0]["value"].is_number());
    }
}
