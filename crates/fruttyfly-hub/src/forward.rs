//! Distributed forward: run the fly's propagate step across mesh peers.
//!
//! The brain's propagation matrix is cut into one slab per population; every
//! slab is uploaded to the hub weight store, dispatched as its own
//! `weights_matvec` group (shards split the slab's rows across peers), and the
//! verified partial vectors are assembled back into the full current vector.
//! The fly keeps the spike assembly (k-WTA + fire) locally - the mesh only
//! carries the propagation.
//!
//! The `weights_matvec_block` lane cannot carry this today: the hub keeps only
//! `max_err_model` for block tasks (no per-item partial vectors in the group
//! results) and routes block tasks to browser peers only. The block body
//! helper stays in [`crate::ops`] for the lanes that do not need the values.

use std::ops::Range;

use serde::Serialize;

use crate::client::{GroupResults, HubClient};
use crate::ops;
use crate::transport::HubTransport;

/// One population's row slice of the propagation matrix, ready to ship.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PopulationSlab {
    pub name: &'static str,
    /// Tensor name in the hub weight store.
    pub tensor: String,
    /// Row offset of this population in the full current vector.
    pub offset: usize,
    pub rows: usize,
    pub cols: usize,
    /// Row-major `rows x cols` weights.
    pub weights: Vec<f32>,
}

/// Hub tensor name for one population slab.
pub fn slab_tensor(name: &str) -> String {
    format!("fruttyfly.pop.{name}")
}

/// Cut the dense `dim x dim` propagation matrix into population slabs.
///
/// `populations` are `(name, row range)` pairs in connectome order; the
/// ranges must tile `0..dim` (see `fruttyfly_core::circuits::Groups`).
pub fn slabs_from_matrix(
    w: &[f32],
    dim: usize,
    populations: &[(&'static str, Range<usize>)],
) -> Vec<PopulationSlab> {
    assert_eq!(w.len(), dim * dim, "propagation matrix shape");
    populations
        .iter()
        .map(|(name, range)| {
            assert!(range.end <= dim, "{name}: range past the matrix");
            let rows = range.len();
            let mut weights = Vec::with_capacity(rows * dim);
            for r in range.clone() {
                weights.extend_from_slice(&w[r * dim..(r + 1) * dim]);
            }
            PopulationSlab {
                name,
                tensor: slab_tensor(name),
                offset: range.start,
                rows,
                cols: dim,
                weights,
            }
        })
        .collect()
}

/// Spike vector as f32 (the hub's matvec input is f32).
pub fn spikes_f32(spikes: &[bool]) -> Vec<f32> {
    spikes.iter().map(|s| f32::from(u8::from(*s))).collect()
}

/// Largest divisor of `rows` not above `requested`.
///
/// The hub requires every slab's rows to split evenly into its shards, and a
/// one-row population (APL) can only run as a single shard.
pub fn shards_for(rows: usize, requested: usize) -> usize {
    let cap = requested.max(1).min(rows.max(1));
    (1..=cap)
        .rev()
        .find(|s| rows.is_multiple_of(*s))
        .unwrap_or(1)
}

/// What one population's matvec group did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PopulationOutcome {
    pub name: &'static str,
    pub offset: usize,
    pub rows: usize,
    /// Weight chunks uploaded for this slab.
    pub chunks: usize,
    pub group: String,
    pub shards: usize,
    pub shards_done: usize,
    pub complete: bool,
    pub peers: Vec<u64>,
    pub max_err_model: f64,
    /// The assembled partial vector (empty when the group never completed).
    pub partial: Vec<f32>,
    pub waited_secs: u64,
    pub last_error: Option<String>,
}

/// One distributed forward round.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForwardReport {
    pub populations: Vec<PopulationOutcome>,
    /// Assembled current vector in population order.
    pub currents: Vec<f32>,
    /// Wall time of the whole round (upload + enqueue + gather + assemble).
    pub wall_ms: f64,
}

impl ForwardReport {
    /// Every population's group came back.
    pub fn complete(&self) -> bool {
        !self.populations.is_empty() && self.populations.iter().all(|p| p.complete)
    }

    /// Worst hub-verified error over the populations.
    pub fn max_err_model(&self) -> f64 {
        self.populations
            .iter()
            .map(|p| p.max_err_model)
            .fold(0.0, f64::max)
    }

    /// Unique peers that ran a shard, in id order.
    pub fn peers(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self
            .populations
            .iter()
            .flat_map(|p| p.peers.iter().copied())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// Upload one slab (content-addressed chunks) and register it. Returns the
/// number of chunks.
pub fn upload_slab<T: HubTransport>(
    client: &HubClient<T>,
    slab: &PopulationSlab,
) -> Result<usize, String> {
    let bytes = ops::f32_le_bytes(&slab.weights);
    let mut chunks = Vec::new();
    for slice in ops::chunk_slices(&bytes, ops::DEFAULT_CHUNK_BYTES) {
        chunks.push(client.upload_chunk(slice)?);
    }
    client.register_tensor(&slab.tensor, &[slab.rows as u64, slab.cols as u64], &chunks)?;
    Ok(chunks.len())
}

/// Enqueue one population's matvec; returns the group id.
pub fn dispatch_slab<T: HubTransport>(
    client: &HubClient<T>,
    slab: &PopulationSlab,
    x: &[f32],
    shards: usize,
) -> Result<String, String> {
    let enq = client.enqueue(&ops::weights_matvec_body(&slab.tensor, shards, x))?;
    enq.get("group_id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("{}: enqueue response without group_id", slab.name))
}

/// Poll one group until it completes or `wait_secs` runs out.
///
/// Transport errors are recorded, not fatal (fail-open like every hub wire).
pub fn gather<T: HubTransport>(
    client: &HubClient<T>,
    group: &str,
    shards: usize,
    wait_secs: u64,
) -> (GroupResults, u64, Option<String>) {
    let mut latest = GroupResults::default();
    let mut last_error = None;
    let mut waited = 0u64;
    loop {
        match client.group_results(group) {
            Ok(g) => {
                latest = g;
                if latest.complete(shards) {
                    break;
                }
            }
            Err(e) => last_error = Some(e),
        }
        if waited >= wait_secs.max(1) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        waited += 1;
    }
    (latest, waited, last_error)
}

/// Place every population's assembled partial at its row offset.
///
/// A population whose group never completed keeps zeros - the report says
/// `complete: false` instead of pretending it ran.
pub fn assemble(slabs: &[PopulationSlab], groups: &[GroupResults]) -> Vec<f32> {
    let len = slabs.iter().map(|s| s.offset + s.rows).max().unwrap_or(0);
    let mut out = vec![0.0f32; len];
    for (slab, g) in slabs.iter().zip(groups) {
        for (i, v) in g.assembled().iter().take(slab.rows).enumerate() {
            out[slab.offset + i] = *v;
        }
    }
    out
}

/// One distributed forward round.
///
/// Ships every slab, enqueues one `weights_matvec` group per population,
/// gathers the verified partials and assembles the currents. The caller
/// compares them with the local brain and decides what to do (MB-3 keeps the
/// local brain as the default fallback).
pub fn distributed_forward<T: HubTransport>(
    client: &HubClient<T>,
    slabs: &[PopulationSlab],
    x: &[f32],
    requested_shards: usize,
    wait_secs: u64,
) -> Result<ForwardReport, String> {
    let started = std::time::Instant::now();
    let mut chunk_counts = Vec::with_capacity(slabs.len());
    for slab in slabs {
        chunk_counts.push(upload_slab(client, slab)?);
    }
    let mut groups = Vec::with_capacity(slabs.len());
    for slab in slabs {
        let shards = shards_for(slab.rows, requested_shards);
        groups.push((dispatch_slab(client, slab, x, shards)?, shards));
    }
    let mut populations = Vec::with_capacity(slabs.len());
    let mut results = Vec::with_capacity(slabs.len());
    for (i, (slab, (group, shards))) in slabs.iter().zip(groups).enumerate() {
        let (g, waited_secs, last_error) = gather(client, &group, shards, wait_secs);
        let peers = g
            .results
            .iter()
            .filter_map(|r| r.peer_id)
            .collect::<Vec<u64>>();
        populations.push(PopulationOutcome {
            name: slab.name,
            offset: slab.offset,
            rows: slab.rows,
            chunks: chunk_counts[i],
            group: group.clone(),
            shards,
            shards_done: g.shards_done,
            complete: g.complete(shards),
            peers,
            max_err_model: g.max_err_model(),
            partial: g.assembled(),
            waited_secs,
            last_error,
        });
        results.push(g);
    }
    let currents = assemble(slabs, &results);
    Ok(ForwardReport {
        populations,
        currents,
        wall_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use serde_json::json;

    use super::*;
    use crate::client::ShardResult;

    type CallLog = std::rc::Rc<RefCell<Vec<(String, String, Option<serde_json::Value>)>>>;

    #[derive(Default)]
    struct Fake {
        calls: CallLog,
        replies: RefCell<VecDeque<Result<serde_json::Value, String>>>,
    }

    impl Fake {
        fn with(replies: Vec<Result<serde_json::Value, String>>) -> Self {
            Self {
                calls: std::rc::Rc::new(RefCell::new(Vec::new())),
                replies: RefCell::new(replies.into()),
            }
        }

        /// Shared call log; read it after the client took the fake.
        fn handle(&self) -> CallLog {
            self.calls.clone()
        }
    }

    impl HubTransport for Fake {
        fn get(&self, path: &str) -> Result<serde_json::Value, String> {
            self.calls
                .borrow_mut()
                .push(("GET".into(), path.into(), None));
            self.replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err("no reply".into()))
        }

        fn post(&self, path: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
            self.calls
                .borrow_mut()
                .push(("POST".into(), path.into(), Some(body.clone())));
            self.replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err("no reply".into()))
        }
    }

    fn group(partial: Vec<f32>) -> GroupResults {
        GroupResults {
            group_id: "g".into(),
            shards_done: 1,
            results: vec![ShardResult {
                task_id: "mt-1-0".into(),
                shard_index: 0,
                shards: 1,
                peer_id: Some(39),
                row_start: 0,
                row_end: partial.len() as u64,
                max_err_model: 1e-7,
                elapsed_ms: 1.0,
                partial,
            }],
        }
    }

    #[test]
    fn slabs_cut_the_matrix_by_population() {
        // 3x3 matrix, rows: [1 2 3; 4 5 6; 7 8 9].
        let w: Vec<f32> = (1..=9).map(|v| v as f32).collect();
        let slabs = slabs_from_matrix(&w, 3, &[("a", 0..2), ("b", 2..3)]);
        assert_eq!(slabs.len(), 2);
        assert_eq!(slabs[0].name, "a");
        assert_eq!(slabs[0].offset, 0);
        assert_eq!(slabs[0].rows, 2);
        assert_eq!(slabs[0].weights, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(slabs[1].offset, 2);
        assert_eq!(slabs[1].weights, vec![7.0, 8.0, 9.0]);
        assert_eq!(slabs[0].tensor, "fruttyfly.pop.a");
        assert_eq!(slabs[0].cols, 3);
    }

    #[test]
    fn shards_split_rows_evenly_or_shrink() {
        assert_eq!(shards_for(1, 4), 1, "APL is one row");
        assert_eq!(shards_for(64, 2), 2);
        assert_eq!(shards_for(64, 8), 8);
        assert_eq!(shards_for(8, 3), 2, "8 is not divisible by 3");
        assert_eq!(shards_for(0, 4), 1, "empty slab still names one shard");
        assert_eq!(shards_for(16, 0), 1, "requested is clamped to >= 1");
    }

    #[test]
    fn spikes_become_f32_flags() {
        assert_eq!(spikes_f32(&[true, false, true]), vec![1.0, 0.0, 1.0]);
        assert_eq!(spikes_f32(&[]), Vec::<f32>::new());
    }

    #[test]
    fn assemble_places_partials_at_their_offsets() {
        let w = vec![1.0, 0.0, 0.0, 1.0];
        let slabs = slabs_from_matrix(&w, 2, &[("a", 0..1), ("b", 1..2)]);
        let currents = assemble(&slabs, &[group(vec![1.0]), group(vec![2.0])]);
        assert_eq!(currents, vec![1.0, 2.0]);
    }

    #[test]
    fn incomplete_group_keeps_zeros() {
        let w = vec![1.0, 0.0, 0.0, 1.0];
        let slabs = slabs_from_matrix(&w, 2, &[("a", 0..1), ("b", 1..2)]);
        let currents = assemble(&slabs, &[group(vec![1.0]), GroupResults::default()]);
        assert_eq!(currents, vec![1.0, 0.0]);
    }

    #[test]
    fn distributed_forward_uploads_dispatches_and_assembles() {
        // One 2x2 population: W = [[1,0],[0,1]], x = [3,4], 2 shards ->
        // shard 0 returns [3] (row 0), shard 1 returns [4] (row 1).
        let fake = Fake::with(vec![
            Ok(json!({ "key": "a".repeat(64), "bytes": 16 })),
            Ok(json!({ "ok": true })),
            Ok(json!({ "ok": true, "group_id": "g-7" })),
            Ok(json!({
                "ok": true, "group_id": "g-7", "shards_done": 2,
                "results": [
                    { "task_id": "mt-7-0", "shard_index": 0, "shards": 2, "peer_id": 39,
                      "row_start": 0, "row_end": 1, "max_err_model": 1e-7, "elapsed_ms": 2.0,
                      "partial": [3.0] },
                    { "task_id": "mt-7-1", "shard_index": 1, "shards": 2, "peer_id": 45,
                      "row_start": 1, "row_end": 2, "max_err_model": 2e-7, "elapsed_ms": 3.0,
                      "partial": [4.0] }
                ]
            })),
        ]);
        let calls = fake.handle();
        let client = HubClient::new(fake);
        let w = vec![1.0, 0.0, 0.0, 1.0];
        let slabs = slabs_from_matrix(&w, 2, &[("whole", 0..2)]);
        let report = distributed_forward(&client, &slabs, &[3.0, 4.0], 2, 5).expect("forward");
        assert_eq!(report.currents, vec![3.0, 4.0]);
        assert!(report.complete());
        assert_eq!(report.peers(), vec![39, 45]);
        assert_eq!(report.max_err_model(), 2e-7);
        assert_eq!(report.populations[0].chunks, 1);
        let calls = calls.borrow();
        assert_eq!(calls[0].1, "/api/wgpu/weights/chunk");
        assert_eq!(calls[1].1, "/api/wgpu/weights/register_tensor");
        assert_eq!(calls[2].1, "/api/wgpu/task/enqueue");
        let body = calls[2].2.as_ref().unwrap();
        assert_eq!(body["op"], "weights_matvec");
        assert_eq!(body["tensor"], "fruttyfly.pop.whole");
        assert_eq!(body["shards"], 2);
        assert_eq!(calls[3].1, "/api/wgpu/task/result?group=g-7");
    }

    #[test]
    fn distributed_forward_survives_a_gather_error() {
        let fake = Fake::with(vec![
            Ok(json!({ "key": "a".repeat(64) })),
            Ok(json!({ "ok": true })),
            Ok(json!({ "ok": true, "group_id": "g-8" })),
            Err("hub busy".into()),
            Ok(json!({ "ok": true, "group_id": "g-8", "shards_done": 1,
                "results": [{ "task_id": "mt-8-0", "shard_index": 0, "shards": 1,
                    "peer_id": 39, "row_start": 0, "row_end": 1, "max_err_model": 5e-7,
                    "elapsed_ms": 1.0, "partial": [2.0] }] })),
        ]);
        let client = HubClient::new(fake);
        let slabs = slabs_from_matrix(&[2.0], 1, &[("one", 0..1)]);
        let report = distributed_forward(&client, &slabs, &[1.0], 1, 2).expect("forward");
        assert_eq!(report.currents, vec![2.0]);
        assert!(report.complete());
    }
}
