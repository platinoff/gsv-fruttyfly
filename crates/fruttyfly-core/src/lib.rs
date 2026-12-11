//! Fruttyfly core - a small digital fly organism for the GSV ecosystem.
//!
//! The crate is deliberately dependency-light (`serde` only): it is the part
//! of the fly that must run identically on the hub, in a wasm browser tab, and
//! inside tests. Networking lives in `fruttyfly-hub`, the web surface in
//! `fruttyfly-lab`.
//!
//! Boundaries (see `docs/CONCEPT.md`):
//! - a spiking-circuit *model* inspired by Drosophila, not a whole-brain replica;
//! - mushroom-body-style associative learning, not a claim about insect qualia;
//! - every capability the fly "uses" is an explicit GSV affordance, logged.

#![forbid(unsafe_code)]

pub mod benchmark;
pub mod body;
pub mod circuits;
pub mod connectome;
pub mod flywire;
pub mod learning;
pub mod linalg;
pub mod neuron;
pub mod organism;
pub mod raster;
pub mod rng;
pub mod stats;
pub mod world;

pub use benchmark::{
    run_foraging_benchmark, run_learning_benchmark, ForagingBenchmark, ForagingRow,
    LearningBenchmark, FORAGING_EPISODES,
};
pub use body::{Body, MotorCommand};
pub use circuits::{FlyBrain, Groups};
pub use connectome::{Connectome, ConnectomeConfig, ConnectomeError, Edge, NeuronSpec};
pub use flywire::{
    FlywireConnection, FlywireError, FlywireNeuron, FlywireSource, FlywireSubset,
    CONNECTIVITY_LICENSE, ZENODO_RECORD,
};
pub use learning::{Affordance, CapabilityPolicy, RewardBaseline, ThreeFactorRule};
pub use linalg::{dense_matvec, max_abs_diff};
pub use organism::{Checkpoint, EpisodeReport, Organism, TickReport};
pub use raster::SpikeRaster;
pub use rng::Rng;
pub use stats::Stats;
pub use world::{Food, World};

/// Crate version, mirrored from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
