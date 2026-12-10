//! Typed GSV hub client.
//!
//! The hub is fail-open infrastructure: a missing hub must never stop the fly
//! from living locally. Callers get `Result` and decide; the CLI/lab degrade.

use serde::Serialize;
use serde_json::Value;

use crate::ops;
use crate::transport::HubTransport;

/// One mesh peer row as reported by `GET /api/wgpu/mesh`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeerRow {
    pub peer_id: u64,
    pub adapter: String,
    pub device_class: String,
    pub alive: bool,
    pub ready: bool,
    pub age_secs: u64,
}

impl PeerRow {
    fn from_wire(v: &Value) -> Option<Self> {
        Some(Self {
            peer_id: v.get("peer_id")?.as_u64()?,
            adapter: v
                .get("adapter")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            device_class: v
                .get("device_class")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            alive: v.get("alive").and_then(Value::as_bool).unwrap_or(false),
            ready: v.get("ready").and_then(Value::as_bool).unwrap_or(false),
            age_secs: v.get("age_secs").and_then(Value::as_u64).unwrap_or(0),
        })
    }
}

/// One peer load row from the mesh `capability` array.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CapabilityRow {
    pub peer_id: u64,
    pub adapter: String,
    pub device_class: String,
    pub alive: bool,
    pub mflops_max: f64,
    pub ops_per_sec_max: f64,
    pub claimed_now: u64,
    pub concurrent_limit: u64,
    pub within_quota: bool,
    pub last_task: Option<String>,
}

impl CapabilityRow {
    fn from_wire(v: &Value) -> Option<Self> {
        Some(Self {
            peer_id: v.get("peer_id")?.as_u64()?,
            adapter: v
                .get("adapter")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            device_class: v
                .get("device_class")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            alive: v.get("alive").and_then(Value::as_bool).unwrap_or(false),
            mflops_max: v.get("mflops_max").and_then(Value::as_f64).unwrap_or(0.0),
            ops_per_sec_max: v
                .get("ops_per_sec_max")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            claimed_now: v.get("claimed_now").and_then(Value::as_u64).unwrap_or(0),
            concurrent_limit: v
                .get("concurrent_limit")
                .and_then(Value::as_u64)
                .unwrap_or(1),
            within_quota: v
                .get("within_quota")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            last_task: v
                .get("last_task")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        })
    }
}

/// Host and cluster load from `GET /api/sys/metrics`.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SysLoad {
    pub cpu_pct: f64,
    pub ram_load_pct: f64,
    pub ram_used_mb: f64,
    pub ram_total_mb: f64,
    pub disk_free_gb: f64,
    pub disk_used_pct: f64,
    pub mesh_alive: u64,
    pub mesh_cores_alive: u64,
    pub mesh_device_gb_alive: u64,
}

impl SysLoad {
    /// Parse the hub wire tolerantly: missing sections are zero, never an error.
    pub fn from_wire(v: &Value) -> Self {
        let empty = Value::Null;
        let hub = v.get("hub").unwrap_or(&empty);
        let mesh = v.get("mesh").unwrap_or(&empty);
        let num = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let count = |o: &Value, k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
        Self {
            cpu_pct: num(hub, "cpu_pct"),
            ram_load_pct: num(hub, "ram_load_pct"),
            ram_used_mb: num(hub, "ram_used_mb"),
            ram_total_mb: num(hub, "ram_total_mb"),
            disk_free_gb: num(hub, "disk_free_gb"),
            disk_used_pct: num(hub, "disk_used_pct"),
            mesh_alive: count(mesh, "alive"),
            mesh_cores_alive: count(mesh, "cores_alive"),
            mesh_device_gb_alive: count(mesh, "device_gb_alive"),
        }
    }
}

/// Compact view of the mesh wire the fly cares about.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MeshSummary {
    pub peers: Vec<PeerRow>,
    pub queued: u64,
    pub claimed: u64,
    pub done: u64,
    pub failed: u64,
    pub best_peer: Option<u64>,
    pub capability: Vec<CapabilityRow>,
}

impl MeshSummary {
    /// Parse the hub wire tolerantly: unknown/missing fields never fail the fly.
    pub fn from_wire(v: &Value) -> Self {
        let peers = v
            .get("peers")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().filter_map(PeerRow::from_wire).collect())
            .unwrap_or_default();
        let count = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        let capability = v
            .get("capability")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().filter_map(CapabilityRow::from_wire).collect())
            .unwrap_or_default();
        Self {
            peers,
            queued: count("queued"),
            claimed: count("claimed"),
            done: count("done"),
            failed: count("failed"),
            best_peer: v
                .get("best_peer")
                .and_then(|b| b.get("peer_id"))
                .and_then(Value::as_u64),
            capability,
        }
    }

    /// Peers whose lease is alive.
    pub fn alive(&self) -> usize {
        self.peers.iter().filter(|p| p.alive).count()
    }

    /// Alive peers that also carry fresh proofs (can take heavyweight work).
    pub fn ready_alive(&self) -> usize {
        self.peers.iter().filter(|p| p.alive && p.ready).count()
    }
}

/// One verified shard result from `GET /api/wgpu/task/result?group=...`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShardResult {
    pub task_id: String,
    pub shard_index: u64,
    pub shards: u64,
    pub peer_id: Option<u64>,
    pub row_start: u64,
    pub row_end: u64,
    /// Hub-side error against its own Rust reference (`weights_matvec` only).
    pub max_err_model: f64,
    pub elapsed_ms: f64,
    /// The shard's output vector (`weights_matvec` only).
    pub partial: Vec<f32>,
}

impl ShardResult {
    fn from_wire(v: &Value) -> Option<Self> {
        Some(Self {
            task_id: v.get("task_id")?.as_str()?.to_string(),
            shard_index: v.get("shard_index")?.as_u64()?,
            shards: v.get("shards").and_then(Value::as_u64).unwrap_or(1),
            peer_id: v.get("peer_id").and_then(Value::as_u64),
            row_start: v.get("row_start").and_then(Value::as_u64).unwrap_or(0),
            row_end: v.get("row_end").and_then(Value::as_u64).unwrap_or(0),
            max_err_model: v
                .get("max_err_model")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
            elapsed_ms: v.get("elapsed_ms").and_then(Value::as_f64).unwrap_or(0.0),
            partial: v
                .get("partial")
                .and_then(Value::as_array)
                .map(|rows| {
                    rows.iter()
                        .filter_map(Value::as_f64)
                        .map(|f| f as f32)
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

/// Verified per-shard results of one task group, ordered by shard index.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GroupResults {
    pub group_id: String,
    pub shards_done: usize,
    pub results: Vec<ShardResult>,
}

impl GroupResults {
    /// Parse the hub wire tolerantly: unknown/missing fields never fail the fly.
    pub fn from_wire(v: &Value) -> Self {
        let mut results: Vec<ShardResult> = v
            .get("results")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().filter_map(ShardResult::from_wire).collect())
            .unwrap_or_default();
        results.sort_by_key(|r| r.shard_index);
        Self {
            group_id: v
                .get("group_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            shards_done: v
                .get("shards_done")
                .and_then(Value::as_u64)
                .unwrap_or(results.len() as u64) as usize,
            results,
        }
    }

    /// Concatenate the shard partials in shard order (row ranges are contiguous).
    pub fn assembled(&self) -> Vec<f32> {
        self.results
            .iter()
            .flat_map(|r| r.partial.iter().copied())
            .collect()
    }

    /// Worst hub-verified error over the shards.
    pub fn max_err_model(&self) -> f64 {
        self.results
            .iter()
            .map(|r| r.max_err_model)
            .fold(0.0, f64::max)
    }

    /// All requested shards came back.
    pub fn complete(&self, shards: usize) -> bool {
        self.shards_done >= shards && self.results.len() >= shards
    }
}

/// Counters of a bounded poll loop.
///
/// Transport errors are data, not fatal: the fly keeps living when the hub is
/// down (fail-open), and the loop reports what happened instead of dying.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PollStats {
    pub polls: u32,
    pub tasks: u32,
    pub idle: u32,
    pub errors: u32,
    pub last_error: Option<String>,
}

impl PollStats {
    /// Every poll so far failed - the hub is unreachable.
    pub fn hub_down(&self) -> bool {
        self.polls > 0 && self.errors == self.polls
    }
}

/// Hub client over any [`HubTransport`].
pub struct HubClient<T: HubTransport> {
    transport: T,
    peer_id: Option<u64>,
}

impl<T: HubTransport> HubClient<T> {
    /// Client over `transport` (no peer identity yet).
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            peer_id: None,
        }
    }

    /// This fly's mesh peer id, once joined.
    pub fn peer_id(&self) -> Option<u64> {
        self.peer_id
    }

    /// `GET /api/health`.
    pub fn health(&self) -> Result<Value, String> {
        self.transport.get("/api/health")
    }

    /// `GET /api/wgpu/mesh` parsed into a summary.
    pub fn mesh(&self) -> Result<MeshSummary, String> {
        let v = self.transport.get("/api/wgpu/mesh")?;
        Ok(MeshSummary::from_wire(&v))
    }

    /// `GET /api/sys/metrics` parsed into host + cluster load.
    pub fn system(&self) -> Result<SysLoad, String> {
        let v = self.transport.get("/api/sys/metrics")?;
        Ok(SysLoad::from_wire(&v))
    }

    /// `GET /api/wgpu/task/result?group=...` - the verified shard vectors.
    pub fn group_results(&self, group: &str) -> Result<GroupResults, String> {
        let v = self
            .transport
            .get(&format!("/api/wgpu/task/result?group={group}"))?;
        Ok(GroupResults::from_wire(&v))
    }

    /// `POST /api/wgpu/peer/join`; remembers the assigned peer id.
    pub fn join(
        &mut self,
        adapter: &str,
        ua: &str,
        device_class: &str,
        cores: u64,
        device_memory: u64,
    ) -> Result<u64, String> {
        let body = ops::join_body(adapter, ua, device_class, cores, device_memory);
        let v = self.transport.post("/api/wgpu/peer/join", &body)?;
        let id = v
            .get("peer_id")
            .and_then(Value::as_u64)
            .ok_or("join response without peer_id")?;
        self.peer_id = Some(id);
        Ok(id)
    }

    /// `POST /api/wgpu/task/enqueue` with an arbitrary task body.
    pub fn enqueue(&self, body: &Value) -> Result<Value, String> {
        self.transport.post("/api/wgpu/task/enqueue", body)
    }

    /// `POST /api/wgpu/task/poll`: the next task, or `None` when the hub has
    /// nothing for this peer.
    pub fn poll(&self) -> Result<Option<Value>, String> {
        let peer_id = self.peer_id.ok_or("poll before join")?;
        let v = self.transport.post(
            "/api/wgpu/task/poll",
            &serde_json::json!({ "peer_id": peer_id }),
        )?;
        Ok(match v.get("task") {
            None | Some(Value::Null) => None,
            Some(task) => Some(task.clone()),
        })
    }

    /// One iteration of the poll loop: refreshes the lease when the hub is up,
    /// records and swallows the error when it is not. Returns a task if any.
    pub fn poll_round(&self, stats: &mut PollStats) -> Option<Value> {
        stats.polls += 1;
        match self.poll() {
            Ok(Some(task)) => {
                stats.tasks += 1;
                Some(task)
            }
            Ok(None) => {
                stats.idle += 1;
                None
            }
            Err(e) => {
                stats.errors += 1;
                stats.last_error = Some(e);
                None
            }
        }
    }

    /// `POST /api/wgpu/task/result` - the peer's done/failed envelope.
    pub fn post_result(&self, body: &Value) -> Result<Value, String> {
        self.transport.post("/api/wgpu/task/result", body)
    }

    /// `POST /api/wgpu/weights/chunk`; returns the hub's content-addressed key.
    pub fn upload_chunk(&self, bytes: &[u8]) -> Result<String, String> {
        let v = self
            .transport
            .post("/api/wgpu/weights/chunk", &ops::chunk_body(bytes))?;
        v.get("key")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "chunk response without key".to_string())
    }

    /// `POST /api/wgpu/weights/register_tensor`.
    pub fn register_tensor(
        &self,
        name: &str,
        dims: &[u64],
        chunks: &[String],
    ) -> Result<Value, String> {
        self.transport.post(
            "/api/wgpu/weights/register_tensor",
            &ops::register_tensor_body(name, dims, chunks),
        )
    }

    /// Enqueue a real-weights matvec on the mesh.
    pub fn dispatch_matvec(&self, tensor: &str, shards: usize, x: &[f32]) -> Result<Value, String> {
        self.enqueue(&ops::weights_matvec_body(tensor, shards, x))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<(String, String, Option<Value>)>>,
        replies: RefCell<VecDeque<Result<Value, String>>>,
    }

    impl Fake {
        fn with(replies: Vec<Result<Value, String>>) -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                replies: RefCell::new(replies.into()),
            }
        }

        fn calls(&self) -> Vec<(String, String, Option<Value>)> {
            self.calls.borrow().clone()
        }
    }

    impl HubTransport for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            self.calls
                .borrow_mut()
                .push(("GET".into(), path.into(), None));
            self.replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err("no reply".into()))
        }

        fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
            self.calls
                .borrow_mut()
                .push(("POST".into(), path.into(), Some(body.clone())));
            self.replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err("no reply".into()))
        }
    }

    #[test]
    fn join_sends_identity_and_remembers_peer() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true, "peer_id": 44 }))]);
        let mut client = HubClient::new(fake);
        let id = client
            .join("fruttyfly-sim", "gsv-fruttyfly/0.1", "fruttyfly-sim", 8, 16)
            .unwrap();
        assert_eq!(id, 44);
        assert_eq!(client.peer_id(), Some(44));
        let calls = client.transport.calls();
        assert_eq!(calls[0].0, "POST");
        assert_eq!(calls[0].1, "/api/wgpu/peer/join");
        assert_eq!(
            calls[0].2.as_ref().unwrap()["device_class"],
            "fruttyfly-sim"
        );
    }

    #[test]
    fn join_without_peer_id_is_an_error() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true }))]);
        let mut client = HubClient::new(fake);
        assert!(client.join("a", "u", "c", 1, 1).is_err());
    }

    #[test]
    fn mesh_summary_parses_the_live_wire_shape() {
        let wire = json!({
            "ok": true,
            "peers": [
                { "peer_id": 39, "adapter": "bifrost", "device_class": "phone", "alive": true, "ready": true, "age_secs": 1 },
                { "peer_id": 37, "adapter": "FF-PC", "device_class": "pc-wgpu", "alive": true, "ready": false, "age_secs": 2 },
                { "peer_id": 36, "adapter": "pi4", "device_class": "pc-cpu", "alive": false, "ready": false, "age_secs": 900 }
            ],
            "queued": 2, "claimed": 1, "done": 7, "failed": 0,
            "best_peer": { "peer_id": 39, "mflops_max": 12.0 }
        });
        let s = MeshSummary::from_wire(&wire);
        assert_eq!(s.peers.len(), 3);
        assert_eq!(s.alive(), 2);
        assert_eq!(s.ready_alive(), 1);
        assert_eq!(s.done, 7);
        assert_eq!(s.best_peer, Some(39));
    }

    #[test]
    fn mesh_tolerates_missing_fields() {
        let s = MeshSummary::from_wire(&json!({}));
        assert!(s.peers.is_empty());
        assert_eq!(s.alive(), 0);
        assert_eq!(s.queued, 0);
        assert_eq!(s.best_peer, None);
        assert!(s.capability.is_empty());
    }

    #[test]
    fn capability_rows_parse() {
        let wire = json!({
            "peers": [],
            "capability": [
                { "peer_id": 39, "adapter": "arm/bifrost", "device_class": "phone", "alive": true,
                  "mflops_max": 61.68, "ops_per_sec_max": 117.65, "claimed_now": 0,
                  "concurrent_limit": 1, "within_quota": true, "last_task": "mt-1" },
                { "peer_id": 45, "alive": true }
            ]
        });
        let s = MeshSummary::from_wire(&wire);
        assert_eq!(s.capability.len(), 2);
        assert_eq!(s.capability[0].peer_id, 39);
        assert!((s.capability[0].mflops_max - 61.68).abs() < 1e-9);
        assert_eq!(s.capability[0].last_task.as_deref(), Some("mt-1"));
        // missing fields default instead of dropping the row
        assert_eq!(s.capability[1].concurrent_limit, 1);
        assert_eq!(s.capability[1].last_task, None);
    }

    #[test]
    fn sys_load_parses_host_and_cluster() {
        let wire = json!({
            "ok": true,
            "hub": { "cpu_pct": 17.7, "ram_load_pct": 79, "ram_used_mb": 5995, "ram_total_mb": 7560,
                     "disk_free_gb": 25.8, "disk_used_pct": 84.8 },
            "mesh": { "alive": 3, "cores_alive": 28, "device_gb_alive": 8 }
        });
        let s = SysLoad::from_wire(&wire);
        assert!((s.cpu_pct - 17.7).abs() < 1e-9);
        assert_eq!(s.ram_total_mb, 7560.0);
        assert_eq!(s.mesh_alive, 3);
        assert_eq!(s.mesh_cores_alive, 28);
        // tolerant of a partial wire
        assert_eq!(SysLoad::from_wire(&json!({})), SysLoad::default());
    }

    #[test]
    fn system_gets_the_metrics_path() {
        let fake = Fake::with(vec![Ok(json!({ "hub": { "cpu_pct": 1.0 } }))]);
        let client = HubClient::new(fake);
        let s = client.system().unwrap();
        assert_eq!(s.cpu_pct, 1.0);
        let calls = client.transport.calls();
        assert_eq!(calls[0].1, "/api/sys/metrics");
    }

    #[test]
    fn group_results_parse_and_assemble_in_shard_order() {
        let wire = json!({
            "ok": true,
            "group_id": "g-9",
            "shards_done": 2,
            "results": [
                { "task_id": "mt-9-1", "shard_index": 1, "shards": 2, "peer_id": 39,
                  "row_start": 1, "row_end": 2, "max_err_model": 1e-7, "elapsed_ms": 3.0,
                  "partial": [3.0, 4.0] },
                { "task_id": "mt-9-0", "shard_index": 0, "shards": 2, "peer_id": 45,
                  "row_start": 0, "row_end": 1, "max_err_model": 2e-7, "elapsed_ms": 2.0,
                  "partial": [1.0, 2.0] }
            ]
        });
        let g = GroupResults::from_wire(&wire);
        assert_eq!(g.group_id, "g-9");
        assert!(g.complete(2));
        assert!(!g.complete(3));
        assert_eq!(g.assembled(), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(g.max_err_model(), 2e-7);
    }

    #[test]
    fn group_results_tolerate_missing_fields() {
        let g = GroupResults::from_wire(&json!({}));
        assert!(g.results.is_empty());
        assert!(!g.complete(1));
        assert_eq!(g.assembled(), Vec::<f32>::new());
        assert_eq!(g.max_err_model(), 0.0);
    }

    #[test]
    fn group_results_get_includes_the_group_query() {
        let fake = Fake::with(vec![Ok(
            json!({ "ok": true, "group_id": "g-1", "shards_done": 0, "results": [] }),
        )]);
        let client = HubClient::new(fake);
        client.group_results("g-1").unwrap();
        let calls = client.transport.calls();
        assert_eq!(calls[0].0, "GET");
        assert_eq!(calls[0].1, "/api/wgpu/task/result?group=g-1");
    }

    #[test]
    fn poll_before_join_is_an_error() {
        let fake = Fake::with(vec![]);
        let client = HubClient::new(fake);
        assert!(client.poll().is_err());
    }

    #[test]
    fn poll_returns_none_for_null_task() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true, "task": null }))]);
        let mut client = HubClient::new(fake);
        client.peer_id = Some(1);
        assert_eq!(client.poll().unwrap(), None);
    }

    #[test]
    fn poll_returns_the_task() {
        let fake = Fake::with(vec![Ok(
            json!({ "ok": true, "task": { "op": "matmul64", "task_id": "k" } }),
        )]);
        let mut client = HubClient::new(fake);
        client.peer_id = Some(1);
        let task = client.poll().unwrap().unwrap();
        assert_eq!(task["op"], "matmul64");
    }

    #[test]
    fn poll_round_keeps_going_after_transport_errors() {
        let fake = Fake::with(vec![
            Err("connection refused".into()),
            Ok(json!({ "ok": true, "task": null })),
            Ok(json!({ "ok": true, "task": { "op": "matmul64" } })),
        ]);
        let mut client = HubClient::new(fake);
        client.peer_id = Some(7);
        let mut stats = PollStats::default();
        assert_eq!(client.poll_round(&mut stats), None);
        assert!(stats.hub_down(), "one failed poll out of one = down");
        assert_eq!(client.poll_round(&mut stats), None);
        assert!(!stats.hub_down(), "an idle poll is a success");
        assert_eq!(client.poll_round(&mut stats).unwrap()["op"], "matmul64");
        assert_eq!(stats.polls, 3);
        assert_eq!(stats.errors, 1);
        assert_eq!(stats.idle, 1);
        assert_eq!(stats.tasks, 1);
        assert_eq!(stats.last_error.as_deref(), Some("connection refused"));
    }

    #[test]
    fn poll_round_before_join_counts_the_error() {
        let fake = Fake::with(vec![]);
        let client = HubClient::new(fake);
        let mut stats = PollStats::default();
        assert_eq!(client.poll_round(&mut stats), None);
        assert_eq!(stats.errors, 1);
        assert!(stats.hub_down());
        assert!(stats.last_error.as_deref().unwrap_or("").contains("join"));
    }

    #[test]
    fn dispatch_matvec_posts_the_enqueue_body() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true, "group": "g-1" }))]);
        let client = HubClient::new(fake);
        let v = client
            .dispatch_matvec("fruttyfly.kc_mbon", 4, &[0.5, 0.5])
            .unwrap();
        assert_eq!(v["group"], "g-1");
        let calls = client.transport.calls();
        assert_eq!(calls[0].1, "/api/wgpu/task/enqueue");
        let body = calls[0].2.as_ref().unwrap();
        assert_eq!(body["op"], "weights_matvec");
        assert_eq!(body["tensor"], "fruttyfly.kc_mbon");
    }

    #[test]
    fn upload_chunk_returns_hub_key() {
        let fake = Fake::with(vec![Ok(json!({ "key": "ab".repeat(32), "bytes": 5 }))]);
        let client = HubClient::new(fake);
        let key = client.upload_chunk(b"hello").unwrap();
        assert_eq!(key.len(), 64);
    }

    #[test]
    fn register_tensor_posts_dims_and_chunks() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true }))]);
        let client = HubClient::new(fake);
        let chunks = vec!["a".repeat(64), "b".repeat(64)];
        client
            .register_tensor("fruttyfly.kc_mbon", &[8, 64], &chunks)
            .unwrap();
        let calls = client.transport.calls();
        let body = calls[0].2.as_ref().unwrap();
        assert_eq!(body["dims"][0], 8);
        assert_eq!(body["chunks"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn post_result_goes_to_the_result_path() {
        let fake = Fake::with(vec![Ok(json!({ "ok": true, "status": "done" }))]);
        let client = HubClient::new(fake);
        let v = client
            .post_result(&json!({ "peer_id": 46, "task_id": "mt-1", "ok": true }))
            .unwrap();
        assert_eq!(v["status"], "done");
        let calls = client.transport.calls();
        assert_eq!(calls[0].0, "POST");
        assert_eq!(calls[0].1, "/api/wgpu/task/result");
        assert_eq!(calls[0].2.as_ref().unwrap()["task_id"], "mt-1");
    }

    #[test]
    fn transport_errors_propagate() {
        let fake = Fake::with(vec![Err("connection refused".into())]);
        let client = HubClient::new(fake);
        let err = client.health().unwrap_err();
        assert!(err.contains("connection refused"));
    }
}
