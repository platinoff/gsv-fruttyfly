//! GSV hub client - the wires from the fly to the hub and the other devices.
//!
//! Layers:
//! - [`transport`] - the only socket code (`HubTransport` seam + ureq impl);
//! - [`ops`] - pure request bodies and weight-chunk byte handling;
//! - [`client`] - typed calls (`join`, `mesh`, `poll`, `dispatch_matvec`, ...).
//!
//! Everything except [`UreqTransport`] is testable without a network.

pub mod client;
pub mod forward;
pub mod ops;
pub mod placement;
pub mod probe;
pub mod transport;

pub use client::{
    CapabilityRow, GroupResults, HubClient, MeshSummary, PeerRow, PollStats, ShardResult, SysLoad,
};
pub use forward::{distributed_forward, ForwardReport, PopulationSlab};
pub use probe::{op_flops, probe_result};
pub use transport::{HubTransport, UreqTransport};

/// Default hub address on this box.
pub const DEFAULT_HUB: &str = "http://127.0.0.1:9999";

/// Device class this fly advertises when it joins the mesh.
pub const DEVICE_CLASS: &str = "fruttyfly-sim";
