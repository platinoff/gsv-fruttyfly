//! Leaky integrate-and-fire neuron - the only fast neuron model in the
//! scaffold. More biological detail (adaptive threshold, conductance-based
//! synapses) is a later band; the LIF keeps the mesh math honest and mapable
//! onto the hub's matvec/matmul primitives.
//!
//! FF-11 adds spike-frequency adaptation (SFA): every spike raises the
//! effective threshold, which decays exponentially. With the adaptation
//! fields at their defaults (`0`, `1`, `0`) the neuron is the exact same LIF
//! as before, so old connectome/checkpoint JSON keeps its behaviour.

use serde::{Deserialize, Serialize};

fn adapt_decay_default() -> f32 {
    1.0
}

/// Membrane and timing parameters of one LIF neuron.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LifParams {
    /// Membrane time constant (ms).
    pub tau_m_ms: f32,
    /// Resting potential.
    pub v_rest: f32,
    /// Spike threshold.
    pub v_threshold: f32,
    /// Potential after a spike.
    pub v_reset: f32,
    /// Absolute refractory period (ms).
    pub refractory_ms: f32,
    /// Threshold increase per spike (0 = no adaptation).
    #[serde(default)]
    pub adapt_inc: f32,
    /// Per-step decay of the threshold increase (1 = never decays).
    #[serde(default = "adapt_decay_default")]
    pub adapt_decay: f32,
    /// Cap on the threshold increase.
    #[serde(default)]
    pub adapt_max: f32,
}

impl Default for LifParams {
    fn default() -> Self {
        Self {
            tau_m_ms: 20.0,
            v_rest: 0.0,
            v_threshold: 1.0,
            v_reset: 0.0,
            refractory_ms: 2.0,
            adapt_inc: 0.0,
            adapt_decay: 1.0,
            adapt_max: 0.0,
        }
    }
}

/// Mutable state of one neuron between simulation steps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LifState {
    /// Membrane potential.
    pub v: f32,
    /// Remaining refractory time (ms).
    pub refractory_left_ms: f32,
    /// Current threshold increase from spike-frequency adaptation.
    #[serde(default)]
    pub adapt: f32,
}

/// Advance one neuron by `dt_ms` given an external synaptic current.
///
/// Returns `true` when the neuron emitted a spike in this step.
pub fn step(params: &LifParams, state: &mut LifState, input: f32, dt_ms: f32) -> bool {
    let adapt_max = params.adapt_max.max(0.0);
    // Adaptation decays every step, spiking or not.
    state.adapt = (state.adapt * params.adapt_decay).clamp(0.0, adapt_max);
    if state.refractory_left_ms > 0.0 {
        state.refractory_left_ms = (state.refractory_left_ms - dt_ms).max(0.0);
        state.v = params.v_reset;
        return false;
    }
    let dt = dt_ms.max(0.0);
    let leak = dt / params.tau_m_ms.max(1e-3);
    state.v += (params.v_rest - state.v + input) * leak;
    if state.v >= params.v_threshold + state.adapt {
        state.v = params.v_reset;
        state.refractory_left_ms = params.refractory_ms;
        state.adapt = (state.adapt + params.adapt_inc).min(adapt_max);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subthreshold_leaks_toward_rest() {
        let p = LifParams::default();
        let mut s = LifState {
            v: 0.8,
            ..Default::default()
        };
        for _ in 0..50 {
            assert!(!step(&p, &mut s, 0.0, 1.0));
        }
        assert!(s.v.abs() < 0.1, "v={}", s.v);
    }

    #[test]
    fn tonic_input_drives_spikes() {
        let p = LifParams::default();
        let mut s = LifState::default();
        let mut spikes = 0;
        for _ in 0..100 {
            if step(&p, &mut s, 2.0, 1.0) {
                spikes += 1;
            }
        }
        assert!(spikes >= 2, "spikes={spikes}");
    }

    #[test]
    fn weak_input_never_spikes() {
        let p = LifParams::default();
        let mut s = LifState::default();
        for _ in 0..100 {
            assert!(!step(&p, &mut s, 0.01, 1.0));
        }
    }

    #[test]
    fn refractory_blocks_second_spike() {
        let p = LifParams::default();
        let mut s = LifState::default();
        let mut first = None;
        for i in 0..10 {
            if step(&p, &mut s, 50.0, 1.0) {
                first = Some(i);
                break;
            }
        }
        assert!(first.is_some());
        // Immediately after a spike the neuron is refractory and cannot fire.
        assert!(!step(&p, &mut s, 50.0, 1.0));
        assert!(s.refractory_left_ms > 0.0);
    }

    #[test]
    fn spike_resets_potential() {
        let p = LifParams::default();
        let mut s = LifState {
            v: 0.999,
            ..Default::default()
        };
        assert!(step(&p, &mut s, 10.0, 1.0));
        assert_eq!(s.v, p.v_reset);
        assert_eq!(s.refractory_left_ms, p.refractory_ms);
    }

    #[test]
    fn adaptation_bounds_tonic_firing() {
        let p = LifParams {
            adapt_inc: 0.2,
            adapt_decay: 0.9,
            adapt_max: 1.0,
            ..LifParams::default()
        };
        let mut s = LifState::default();
        let mut adapted = 0;
        for _ in 0..1000 {
            if step(&p, &mut s, 5.0, 1.0) {
                adapted += 1;
            }
        }
        let p0 = LifParams::default();
        let mut s0 = LifState::default();
        let mut raw = 0;
        for _ in 0..1000 {
            if step(&p0, &mut s0, 5.0, 1.0) {
                raw += 1;
            }
        }
        assert!(adapted > 0, "adaptation must not silence the neuron");
        assert!(
            adapted < raw,
            "adapted {adapted} spikes vs raw {raw}: no rate reduction"
        );
        assert!(s.adapt <= p.adapt_max);
    }

    #[test]
    fn default_params_have_no_adaptation() {
        let p = LifParams::default();
        let mut s = LifState::default();
        for _ in 0..100 {
            step(&p, &mut s, 2.0, 1.0);
        }
        assert_eq!(s.adapt, 0.0);
    }

    #[test]
    fn old_json_without_adaptation_fields_still_parses() {
        let p: LifParams = serde_json::from_str(
            r#"{"tau_m_ms":20.0,"v_rest":0.0,"v_threshold":1.0,"v_reset":0.0,"refractory_ms":2.0}"#,
        )
        .unwrap();
        assert_eq!(p, LifParams::default());
        let s: LifState = serde_json::from_str(r#"{"v":0.5,"refractory_left_ms":0.0}"#).unwrap();
        assert_eq!(s.adapt, 0.0);
    }
}
