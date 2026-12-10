//! Sparse spiking connectome: neurons + directed weighted edges.
//!
//! The graph is stored as an adjacency list (outgoing edges per neuron) so a
//! step costs `O(neurons + edges)`, never a dense `N x N` matrix. That is what
//! lets the same code run a 10-neuron reflex arc or a 10k-neuron slice of a
//! real connectome.

use serde::{Deserialize, Serialize};

use crate::neuron::{self, LifParams, LifState};

/// One neuron with a stable name and a functional role label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuronSpec {
    pub name: String,
    pub role: String,
    pub params: LifParams,
}

impl NeuronSpec {
    /// Neuron with default LIF parameters.
    pub fn new(name: impl Into<String>, role: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            role: role.into(),
            params: LifParams::default(),
        }
    }
}

/// One directed chemical synapse.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub pre: usize,
    pub post: usize,
    pub weight: f32,
}

/// Why a connectome could not be built.
/// Serializable topology + timing of a connectome (membrane state excluded).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectomeConfig {
    pub neurons: Vec<NeuronSpec>,
    pub edges: Vec<Edge>,
    #[serde(default = "default_dt_ms")]
    pub dt_ms: f32,
}

fn default_dt_ms() -> f32 {
    1.0
}

/// Membrane state of a connectome at one instant (for exact checkpoints).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectomeState {
    pub states: Vec<LifState>,
    pub last_spikes: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectomeError {
    /// No neurons were supplied.
    Empty,
    /// An edge references a neuron index outside the population.
    BadIndex {
        edge: usize,
        pre: usize,
        post: usize,
        neurons: usize,
    },
    /// An edge weight is NaN or infinite.
    NonFiniteWeight { edge: usize },
    /// A topology JSON document could not be parsed or written.
    Json(String),
}

impl std::fmt::Display for ConnectomeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "connectome needs at least one neuron"),
            Self::BadIndex {
                edge,
                pre,
                post,
                neurons,
            } => write!(
                f,
                "edge {edge} references neurons {pre}->{post} outside 0..{neurons}"
            ),
            Self::NonFiniteWeight { edge } => {
                write!(f, "edge {edge} has a non-finite weight")
            }
            Self::Json(e) => write!(f, "connectome json: {e}"),
        }
    }
}

impl std::error::Error for ConnectomeError {}

/// Sparse spiking graph with per-neuron LIF state.
#[derive(Debug, Clone)]
pub struct Connectome {
    neurons: Vec<NeuronSpec>,
    edges: Vec<Edge>,
    states: Vec<LifState>,
    /// Outgoing adjacency: `out[pre] = [(post, weight), ...]`.
    out: Vec<Vec<(usize, f32)>>,
    last_spikes: Vec<bool>,
    last_currents: Vec<f32>,
    dt_ms: f32,
}

impl Connectome {
    /// Build a connectome, validating every edge.
    pub fn new(
        neurons: Vec<NeuronSpec>,
        edges: Vec<Edge>,
        dt_ms: f32,
    ) -> Result<Self, ConnectomeError> {
        if neurons.is_empty() {
            return Err(ConnectomeError::Empty);
        }
        let n = neurons.len();
        let mut out: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n];
        for (i, e) in edges.iter().enumerate() {
            if e.pre >= n || e.post >= n {
                return Err(ConnectomeError::BadIndex {
                    edge: i,
                    pre: e.pre,
                    post: e.post,
                    neurons: n,
                });
            }
            if !e.weight.is_finite() {
                return Err(ConnectomeError::NonFiniteWeight { edge: i });
            }
            out[e.pre].push((e.post, e.weight));
        }
        Ok(Self {
            states: vec![LifState::default(); n],
            last_spikes: vec![false; n],
            last_currents: vec![0.0; n],
            neurons,
            edges,
            out,
            dt_ms: dt_ms.max(1e-3),
        })
    }

    /// Number of neurons.
    pub fn len(&self) -> usize {
        self.neurons.len()
    }

    /// True when there are no neurons (never for a valid connectome).
    pub fn is_empty(&self) -> bool {
        self.neurons.is_empty()
    }

    /// Number of edges.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Neuron specs.
    pub fn neurons(&self) -> &[NeuronSpec] {
        &self.neurons
    }

    /// Edges.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Spikes emitted in the most recent step.
    pub fn last_spikes(&self) -> &[bool] {
        &self.last_spikes
    }

    /// Number of outgoing synapses of a neuron.
    pub fn fan_out(&self, pre: usize) -> usize {
        self.out.get(pre).map_or(0, Vec::len)
    }

    /// Current weight of the `pre -> post` edge, if it exists.
    pub fn weight(&self, pre: usize, post: usize) -> Option<f32> {
        self.edges
            .iter()
            .find(|e| e.pre == pre && e.post == post)
            .map(|e| e.weight)
    }

    /// Rewrite the weight of an existing edge. Returns `false` if absent.
    pub fn set_edge_weight(&mut self, pre: usize, post: usize, weight: f32) -> bool {
        if !weight.is_finite() {
            return false;
        }
        let Some(edge) = self
            .edges
            .iter_mut()
            .find(|e| e.pre == pre && e.post == post)
        else {
            return false;
        };
        edge.weight = weight;
        if let Some(targets) = self.out.get_mut(pre) {
            if let Some(slot) = targets.iter_mut().find(|(p, _)| *p == post) {
                slot.1 = weight;
            }
        }
        true
    }

    /// Synaptic currents for this step: external drive plus spikes from the
    /// previous step routed through the adjacency list.
    pub fn propagate(&self, external: &[f32]) -> Vec<f32> {
        let n = self.neurons.len();
        let mut current = vec![0.0f32; n];
        for (i, slot) in current.iter_mut().enumerate() {
            *slot = external.get(i).copied().unwrap_or(0.0);
        }
        for (pre, targets) in self.out.iter().enumerate() {
            if self.last_spikes.get(pre).copied().unwrap_or(false) {
                for &(post, w) in targets {
                    current[post] += w;
                }
            }
        }
        current
    }

    /// Synaptic currents used by the most recent [`Connectome::fire`].
    pub fn last_currents(&self) -> &[f32] {
        &self.last_currents
    }

    /// Advance every neuron with its current and record spikes.
    pub fn fire(&mut self, currents: &[f32]) -> Vec<bool> {
        let n = self.neurons.len();
        self.last_currents.clear();
        self.last_currents
            .extend((0..n).map(|i| currents.get(i).copied().unwrap_or(0.0)));
        let mut spikes = Vec::with_capacity(n);
        for i in 0..n {
            let input = currents.get(i).copied().unwrap_or(0.0);
            let fired = neuron::step(
                &self.neurons[i].params,
                &mut self.states[i],
                input,
                self.dt_ms,
            );
            spikes.push(fired);
        }
        self.last_spikes = spikes.clone();
        spikes
    }

    /// Convenience: propagate + fire.
    pub fn step(&mut self, external: &[f32]) -> Vec<bool> {
        let currents = self.propagate(external);
        self.fire(&currents)
    }

    /// Membrane potentials (read-only diagnostics).
    pub fn potentials(&self) -> Vec<f32> {
        self.states.iter().map(|s| s.v).collect()
    }

    /// Topology + timing as a serializable config.
    pub fn to_config(&self) -> ConnectomeConfig {
        ConnectomeConfig {
            neurons: self.neurons.clone(),
            edges: self.edges.clone(),
            dt_ms: self.dt_ms,
        }
    }

    /// Fresh connectome (zero membrane state) from a config.
    pub fn from_config(cfg: &ConnectomeConfig) -> Result<Self, ConnectomeError> {
        Self::new(cfg.neurons.clone(), cfg.edges.clone(), cfg.dt_ms)
    }

    /// Pretty JSON of the topology.
    pub fn to_json_pretty(&self) -> Result<String, ConnectomeError> {
        serde_json::to_string_pretty(&self.to_config())
            .map_err(|e| ConnectomeError::Json(e.to_string()))
    }

    /// Parse a topology JSON document (validated like [`Connectome::new`]).
    pub fn from_json(text: &str) -> Result<Self, ConnectomeError> {
        let cfg: ConnectomeConfig =
            serde_json::from_str(text).map_err(|e| ConnectomeError::Json(e.to_string()))?;
        Self::from_config(&cfg)
    }

    /// Snapshot of membrane state + last spike vector.
    pub fn state_snapshot(&self) -> ConnectomeState {
        ConnectomeState {
            states: self.states.clone(),
            last_spikes: self.last_spikes.clone(),
        }
    }

    /// Restore a snapshot; `false` when the shape does not match.
    pub fn restore_state(&mut self, state: &ConnectomeState) -> bool {
        if state.states.len() != self.states.len()
            || state.last_spikes.len() != self.last_spikes.len()
        {
            return false;
        }
        self.states.clone_from(&state.states);
        self.last_spikes.clone_from(&state.last_spikes);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_neuron_net(weight: f32) -> Connectome {
        Connectome::new(
            vec![
                NeuronSpec::new("pre", "sensory"),
                NeuronSpec::new("post", "motor"),
            ],
            vec![Edge {
                pre: 0,
                post: 1,
                weight,
            }],
            1.0,
        )
        .expect("valid net")
    }

    #[test]
    fn rejects_empty_population() {
        assert_eq!(
            Connectome::new(vec![], vec![], 1.0).unwrap_err(),
            ConnectomeError::Empty
        );
    }

    #[test]
    fn rejects_out_of_range_edges() {
        let err = Connectome::new(
            vec![NeuronSpec::new("a", "x")],
            vec![Edge {
                pre: 0,
                post: 3,
                weight: 1.0,
            }],
            1.0,
        )
        .unwrap_err();
        assert!(matches!(err, ConnectomeError::BadIndex { post: 3, .. }));
    }

    #[test]
    fn rejects_non_finite_weights() {
        let err = Connectome::new(
            vec![NeuronSpec::new("a", "x"), NeuronSpec::new("b", "y")],
            vec![Edge {
                pre: 0,
                post: 1,
                weight: f32::NAN,
            }],
            1.0,
        )
        .unwrap_err();
        assert!(matches!(err, ConnectomeError::NonFiniteWeight { edge: 0 }));
    }

    #[test]
    fn spikes_propagate_one_step_later() {
        let mut net = two_neuron_net(5.0);
        // Drive the pre neuron hard for several steps.
        let mut saw_post_input = false;
        for _ in 0..20 {
            let pre_spiked = net.step(&[10.0, 0.0])[0];
            if pre_spiked {
                // Next step must carry the weight into the post neuron.
                let currents = net.propagate(&[0.0, 0.0]);
                if currents[1] >= 5.0 {
                    saw_post_input = true;
                    break;
                }
            }
        }
        assert!(
            saw_post_input,
            "post neuron never received the routed spike"
        );
    }

    #[test]
    fn set_edge_weight_updates_lookup_and_propagation() {
        let mut net = two_neuron_net(1.0);
        assert_eq!(net.weight(0, 1), Some(1.0));
        assert!(net.set_edge_weight(0, 1, 2.5));
        assert_eq!(net.weight(0, 1), Some(2.5));
        assert!(!net.set_edge_weight(0, 1, f32::INFINITY));
        assert!(!net.set_edge_weight(1, 0, 1.0));
    }

    #[test]
    fn fan_out_counts_outgoing_edges() {
        let net = Connectome::new(
            vec![
                NeuronSpec::new("a", "x"),
                NeuronSpec::new("b", "x"),
                NeuronSpec::new("c", "x"),
            ],
            vec![
                Edge {
                    pre: 0,
                    post: 1,
                    weight: 1.0,
                },
                Edge {
                    pre: 0,
                    post: 2,
                    weight: 1.0,
                },
            ],
            1.0,
        )
        .unwrap();
        assert_eq!(net.fan_out(0), 2);
        assert_eq!(net.fan_out(1), 0);
    }

    #[test]
    fn external_current_reaches_every_neuron() {
        let net = two_neuron_net(1.0);
        let currents = net.propagate(&[0.25, 0.5]);
        assert_eq!(currents, vec![0.25, 0.5]);
    }

    #[test]
    fn json_roundtrip_keeps_topology() {
        let net = two_neuron_net(1.5);
        let json = net.to_json_pretty().expect("serialize");
        let back = Connectome::from_json(&json).expect("parse");
        assert_eq!(back.len(), net.len());
        assert_eq!(back.edge_count(), net.edge_count());
        assert_eq!(back.weight(0, 1), Some(1.5));
        assert_eq!(back.neurons(), net.neurons());
        assert_eq!(back.to_config(), net.to_config());
    }

    #[test]
    fn json_parse_errors_are_reported() {
        assert!(matches!(
            Connectome::from_json("{ not json"),
            Err(ConnectomeError::Json(_))
        ));
    }

    #[test]
    fn json_input_is_validated_like_new() {
        let json = r#"{
            "neurons": [{"name":"a","role":"x","params":{"tau_m_ms":20.0,"v_rest":0.0,"v_threshold":1.0,"v_reset":0.0,"refractory_ms":2.0}}],
            "edges": [{"pre":0,"post":1,"weight":1.0}],
            "dt_ms": 1.0
        }"#;
        assert!(matches!(
            Connectome::from_json(json),
            Err(ConnectomeError::BadIndex { .. })
        ));
    }

    #[test]
    fn state_snapshot_roundtrips_exactly() {
        let mut net = two_neuron_net(5.0);
        for _ in 0..10 {
            net.step(&[10.0, 0.0]);
        }
        let snap = net.state_snapshot();
        let mut fresh = two_neuron_net(5.0);
        assert!(fresh.restore_state(&snap));
        assert_eq!(fresh.potentials(), net.potentials());
        assert_eq!(fresh.last_spikes(), net.last_spikes());
        assert_eq!(fresh.step(&[10.0, 0.0]), net.step(&[10.0, 0.0]));
    }

    #[test]
    fn restore_state_rejects_wrong_shape() {
        let mut net = two_neuron_net(1.0);
        let mut snap = net.state_snapshot();
        snap.last_spikes.pop();
        assert!(!net.restore_state(&snap));
    }

    #[test]
    fn json_defaults_dt_when_missing() {
        let json = r#"{
            "neurons": [{"name":"a","role":"x","params":{"tau_m_ms":20.0,"v_rest":0.0,"v_threshold":1.0,"v_reset":0.0,"refractory_ms":2.0}}],
            "edges": []
        }"#;
        let net = Connectome::from_json(json).expect("default dt");
        assert_eq!(net.to_config().dt_ms, 1.0);
    }
}
