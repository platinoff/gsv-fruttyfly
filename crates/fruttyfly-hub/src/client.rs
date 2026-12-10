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

/// Compact view of the mesh wire the fly cares about.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MeshSummary {
    pub peers: Vec<PeerRow>,
    pub queued: u64,
    pub claimed: u64,
    pub done: u64,
    pub failed: u64,
    pub best_peer: Option<u64>,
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
    fn transport_errors_propagate() {
        let fake = Fake::with(vec![Err("connection refused".into())]);
        let client = HubClient::new(fake);
        let err = client.health().unwrap_err();
        assert!(err.contains("connection refused"));
    }
}
