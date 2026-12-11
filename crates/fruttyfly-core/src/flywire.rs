//! FlyWire connectivity subset schema (FF-9).
//!
//! Owner decision (2026-12-11): import only the FlyWire connectivity dump from
//! Zenodo record 10676866, which is licensed **CC BY 4.0**. FlyWire *data
//! products* (annotations, cell types, neuropil labels) are CC BY-NC 4.0 and
//! are **not** imported. No FlyWire data lives in this repository: an importer
//! reads a local file under `data/` (gitignored) and validates the subset here.
//!
//! The subset keeps only what the connectivity license covers: root ids and
//! synapse counts. Cell-type names are annotation data and stay out.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::connectome::{ConnectomeConfig, ConnectomeError, Edge, NeuronSpec};

/// The only license accepted for imported connectivity (owner decision FF-9).
pub const CONNECTIVITY_LICENSE: &str = "CC BY 4.0";
/// Zenodo record holding the FlyWire connectivity release.
pub const ZENODO_RECORD: u64 = 10676866;

/// Where a subset came from and under which terms it may be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlywireSource {
    /// Human-readable dataset name, e.g. `FlyWire FAFB connectivity (Zenodo 10676866)`.
    pub dataset: String,
    /// Must be [`CONNECTIVITY_LICENSE`]; anything else is rejected.
    pub license: String,
    /// Attribution line kept next to any derived artifact.
    pub attribution: String,
}

/// One FlyWire root id. No cell-type or neuropil annotation is carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlywireNeuron {
    pub root_id: u64,
}

/// One aggregate connection row from the connectivity dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlywireConnection {
    pub pre_root_id: u64,
    pub post_root_id: u64,
    pub synapses: u32,
}

/// A validated FlyWire connectivity subset (root ids + synapse counts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlywireSubset {
    pub source: FlywireSource,
    pub neurons: Vec<FlywireNeuron>,
    pub connections: Vec<FlywireConnection>,
    #[serde(default = "default_dt_ms")]
    pub dt_ms: f32,
}

fn default_dt_ms() -> f32 {
    1.0
}

/// Why a subset was rejected.
#[derive(Debug, Clone, PartialEq)]
pub enum FlywireError {
    /// No neurons were supplied.
    Empty,
    /// The source license is not the connectivity license the owner accepted.
    License { got: String },
    /// The same root id appears twice.
    DuplicateRoot { root_id: u64 },
    /// A connection endpoint is not in the neuron list.
    UnknownEndpoint { connection: usize, root_id: u64 },
    /// A connection carries no synapses.
    ZeroSynapses { connection: usize },
    /// The per-synapse weight is NaN, infinite or not positive.
    BadWeightFactor { factor: f32 },
    /// The JSON document could not be parsed.
    Json(String),
    /// The converted topology was rejected by the connectome builder.
    Connectome(ConnectomeError),
}

impl fmt::Display for FlywireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "flywire subset needs at least one neuron"),
            Self::License { got } => write!(
                f,
                "flywire license `{got}` rejected: only `{CONNECTIVITY_LICENSE}` connectivity is allowed"
            ),
            Self::DuplicateRoot { root_id } => {
                write!(f, "flywire root id {root_id} appears twice")
            }
            Self::UnknownEndpoint {
                connection,
                root_id,
            } => write!(
                f,
                "flywire connection {connection} references unknown root id {root_id}"
            ),
            Self::ZeroSynapses { connection } => {
                write!(f, "flywire connection {connection} has no synapses")
            }
            Self::BadWeightFactor { factor } => {
                write!(f, "weight per synapse {factor} must be finite and positive")
            }
            Self::Json(e) => write!(f, "flywire subset json: {e}"),
            Self::Connectome(e) => write!(f, "flywire subset topology: {e}"),
        }
    }
}

impl std::error::Error for FlywireError {}

impl FlywireSubset {
    /// Check the license gate, unique root ids, known endpoints and synapses.
    pub fn validate(&self) -> Result<(), FlywireError> {
        if self.source.license.trim() != CONNECTIVITY_LICENSE {
            return Err(FlywireError::License {
                got: self.source.license.trim().to_string(),
            });
        }
        if self.neurons.is_empty() {
            return Err(FlywireError::Empty);
        }
        let mut roots = BTreeSet::new();
        for neuron in &self.neurons {
            if !roots.insert(neuron.root_id) {
                return Err(FlywireError::DuplicateRoot {
                    root_id: neuron.root_id,
                });
            }
        }
        for (i, connection) in self.connections.iter().enumerate() {
            for root_id in [connection.pre_root_id, connection.post_root_id] {
                if !roots.contains(&root_id) {
                    return Err(FlywireError::UnknownEndpoint {
                        connection: i,
                        root_id,
                    });
                }
            }
            if connection.synapses == 0 {
                return Err(FlywireError::ZeroSynapses { connection: i });
            }
        }
        Ok(())
    }

    /// Convert to the fly's topology format.
    ///
    /// Parallel connectivity rows between the same pair are summed, and each
    /// synapse becomes `weight_per_synapse` of edge weight. Root ids become
    /// neuron names (`flywire:<root_id>`) with the role `flywire`.
    pub fn to_connectome_config(
        &self,
        weight_per_synapse: f32,
    ) -> Result<ConnectomeConfig, FlywireError> {
        if !weight_per_synapse.is_finite() || weight_per_synapse <= 0.0 {
            return Err(FlywireError::BadWeightFactor {
                factor: weight_per_synapse,
            });
        }
        self.validate()?;

        let index: BTreeMap<u64, usize> = self
            .neurons
            .iter()
            .enumerate()
            .map(|(i, n)| (n.root_id, i))
            .collect();
        let neurons = self
            .neurons
            .iter()
            .map(|n| NeuronSpec::new(format!("flywire:{}", n.root_id), "flywire"))
            .collect();
        let mut pairs: BTreeMap<(usize, usize), u64> = BTreeMap::new();
        for connection in &self.connections {
            let pre = index[&connection.pre_root_id];
            let post = index[&connection.post_root_id];
            *pairs.entry((pre, post)).or_default() += u64::from(connection.synapses);
        }
        let edges = pairs
            .into_iter()
            .map(|((pre, post), synapses)| Edge {
                pre,
                post,
                weight: synapses as f32 * weight_per_synapse,
            })
            .collect();
        Ok(ConnectomeConfig {
            neurons,
            edges,
            dt_ms: self.dt_ms,
        })
    }

    /// Parse and validate a subset JSON document.
    pub fn from_json(text: &str) -> Result<Self, FlywireError> {
        let subset: Self =
            serde_json::from_str(text).map_err(|e| FlywireError::Json(e.to_string()))?;
        subset.validate()?;
        Ok(subset)
    }

    /// Pretty JSON of the subset.
    pub fn to_json_pretty(&self) -> Result<String, FlywireError> {
        serde_json::to_string_pretty(self).map_err(|e| FlywireError::Json(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectome::Connectome;

    fn source(license: &str) -> FlywireSource {
        FlywireSource {
            dataset: format!("FlyWire FAFB connectivity (Zenodo {ZENODO_RECORD})"),
            license: license.to_string(),
            attribution: "FlyWire (Dorkenwald et al., Nature 2024), connectivity CC BY 4.0"
                .to_string(),
        }
    }

    fn subset() -> FlywireSubset {
        FlywireSubset {
            source: source(CONNECTIVITY_LICENSE),
            neurons: vec![
                FlywireNeuron {
                    root_id: 720575940600000001,
                },
                FlywireNeuron {
                    root_id: 720575940600000002,
                },
            ],
            connections: vec![
                FlywireConnection {
                    pre_root_id: 720575940600000001,
                    post_root_id: 720575940600000002,
                    synapses: 2,
                },
                FlywireConnection {
                    pre_root_id: 720575940600000001,
                    post_root_id: 720575940600000002,
                    synapses: 3,
                },
                FlywireConnection {
                    pre_root_id: 720575940600000002,
                    post_root_id: 720575940600000001,
                    synapses: 1,
                },
            ],
            dt_ms: 1.0,
        }
    }

    #[test]
    fn rejects_non_commercial_annotations() {
        let mut s = subset();
        s.source.license = "CC BY-NC 4.0".to_string();
        assert_eq!(
            s.validate().unwrap_err(),
            FlywireError::License {
                got: "CC BY-NC 4.0".to_string()
            }
        );
    }

    #[test]
    fn aggregates_parallel_connections() {
        let cfg = subset().to_connectome_config(0.5).expect("valid subset");
        assert_eq!(cfg.neurons.len(), 2);
        assert_eq!(cfg.edges.len(), 2);
        let forward = cfg
            .edges
            .iter()
            .find(|e| e.pre == 0 && e.post == 1)
            .expect("forward edge");
        assert_eq!(forward.weight, 2.5);
        let back = cfg
            .edges
            .iter()
            .find(|e| e.pre == 1 && e.post == 0)
            .expect("back edge");
        assert_eq!(back.weight, 0.5);
    }

    #[test]
    fn converted_topology_builds_a_connectome() {
        let cfg = subset().to_connectome_config(1.0).expect("valid subset");
        let net = Connectome::from_config(&cfg).expect("topology accepted");
        assert_eq!(net.to_config().edges.len(), 2);
    }

    #[test]
    fn rejects_duplicate_root_ids() {
        let mut s = subset();
        s.neurons.push(FlywireNeuron {
            root_id: 720575940600000001,
        });
        assert_eq!(
            s.validate().unwrap_err(),
            FlywireError::DuplicateRoot {
                root_id: 720575940600000001
            }
        );
    }

    #[test]
    fn rejects_unknown_endpoint() {
        let mut s = subset();
        s.connections.push(FlywireConnection {
            pre_root_id: 720575940600000001,
            post_root_id: 42,
            synapses: 1,
        });
        assert_eq!(
            s.validate().unwrap_err(),
            FlywireError::UnknownEndpoint {
                connection: 3,
                root_id: 42
            }
        );
    }

    #[test]
    fn rejects_zero_synapses() {
        let mut s = subset();
        s.connections.push(FlywireConnection {
            pre_root_id: 720575940600000001,
            post_root_id: 720575940600000002,
            synapses: 0,
        });
        assert_eq!(
            s.validate().unwrap_err(),
            FlywireError::ZeroSynapses { connection: 3 }
        );
    }

    #[test]
    fn rejects_non_finite_weight_factor() {
        for factor in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
            assert!(matches!(
                subset().to_connectome_config(factor).unwrap_err(),
                FlywireError::BadWeightFactor { .. }
            ));
        }
    }

    #[test]
    fn json_roundtrip_keeps_the_subset() {
        let s = subset();
        let text = s.to_json_pretty().expect("serialize");
        let back = FlywireSubset::from_json(&text).expect("parse + validate");
        assert_eq!(back, s);
    }
}
