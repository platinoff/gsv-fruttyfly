//! Where the fly's neuron populations live.
//!
//! The local brain is always the default and the fallback; a population only
//! moves to a peer when that peer is alive, ready and within quota. The map is
//! deterministic (peer order from the mesh capability rows, populations in
//! their group order) so the lab can show it and tests can assert it.

use serde::Serialize;
use serde_json::Value;

use crate::client::{CapabilityRow, MeshSummary};

/// One population's home.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PopulationHome {
    pub name: &'static str,
    pub count: usize,
    /// `None` = the local brain.
    pub peer_id: Option<u64>,
}

/// Greedy placement: ready peers take populations round-robin; anything the
/// peers cannot take (or everything, when none is ready) stays local.
pub fn place_populations(
    populations: &[(&'static str, usize)],
    peers: &[CapabilityRow],
) -> Vec<PopulationHome> {
    let ready: Vec<u64> = peers
        .iter()
        .filter(|p| p.alive && p.within_quota)
        .map(|p| p.peer_id)
        .collect();
    populations
        .iter()
        .enumerate()
        .map(|(i, (name, count))| PopulationHome {
            name,
            count: *count,
            peer_id: if ready.is_empty() {
                None
            } else {
                Some(ready[i % ready.len()])
            },
        })
        .collect()
}

/// Placement from the live `GET /api/wgpu/mesh` wire (fail-open to local).
pub fn placement_for_mesh(
    mesh: &Value,
    populations: &[(&'static str, usize)],
) -> Vec<PopulationHome> {
    let summary = MeshSummary::from_wire(mesh);
    place_populations(populations, &summary.capability)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(id: u64, alive: bool, quota: bool) -> CapabilityRow {
        CapabilityRow {
            peer_id: id,
            adapter: "a".into(),
            device_class: "phone".into(),
            alive,
            mflops_max: 1.0,
            ops_per_sec_max: 1.0,
            claimed_now: 0,
            concurrent_limit: 1,
            within_quota: quota,
            last_task: None,
        }
    }

    const POPS: [(&str, usize); 3] = [("kenyon", 64), ("mbon", 8), ("motor", 4)];

    #[test]
    fn no_ready_peer_means_local() {
        let homes = place_populations(&POPS, &[]);
        assert!(homes.iter().all(|h| h.peer_id.is_none()));
        let homes = place_populations(&POPS, &[peer(1, false, true), peer(2, true, false)]);
        assert!(homes.iter().all(|h| h.peer_id.is_none()));
    }

    #[test]
    fn ready_peers_take_populations_round_robin() {
        let homes = place_populations(&POPS, &[peer(39, true, true), peer(45, true, true)]);
        let ids: Vec<_> = homes.iter().map(|h| h.peer_id).collect();
        assert_eq!(ids, vec![Some(39), Some(45), Some(39)]);
        assert_eq!(homes[0].count, 64);
        assert_eq!(homes[0].name, "kenyon");
    }

    #[test]
    fn mesh_wire_drives_the_same_map() {
        let wire = serde_json::json!({
            "capability": [
                { "peer_id": 39, "alive": true, "within_quota": true },
                { "peer_id": 45, "alive": false, "within_quota": true }
            ]
        });
        let homes = placement_for_mesh(&wire, &POPS);
        assert!(homes.iter().all(|h| h.peer_id == Some(39)));
        let empty = placement_for_mesh(&serde_json::json!({}), &POPS);
        assert!(empty.iter().all(|h| h.peer_id.is_none()));
    }
}
