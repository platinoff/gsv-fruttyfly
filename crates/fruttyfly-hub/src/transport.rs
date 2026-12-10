//! Transport seam for talking to the GSV hub.
//!
//! Everything above this trait is pure: request bodies, response parsing,
//! mesh summaries. Tests use an in-memory transport, so the wire logic is
//! covered without a live hub; [`UreqTransport`] is the only real socket.

use std::time::Duration;

use serde_json::Value;

/// Minimal blocking HTTP surface the hub client needs.
pub trait HubTransport {
    /// `GET path` -> JSON.
    fn get(&self, path: &str) -> Result<Value, String>;
    /// `POST path` with a JSON body -> JSON.
    fn post(&self, path: &str, body: &Value) -> Result<Value, String>;
}

/// Plain-HTTP transport (the hub is loopback/LAN, no TLS in the sandbox).
pub struct UreqTransport {
    base: String,
    agent: ureq::Agent,
}

impl UreqTransport {
    /// Transport rooted at e.g. `http://127.0.0.1:9999`.
    pub fn new(base: impl Into<String>) -> Self {
        Self::with_timeout(base, Duration::from_secs(15))
    }

    /// Transport with an explicit per-request timeout (the web lab wants a
    /// short one so a dead hub cannot freeze the page).
    pub fn with_timeout(base: impl Into<String>, timeout: Duration) -> Self {
        let agent = ureq::AgentBuilder::new().timeout(timeout).build();
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            agent,
        }
    }

    /// Hub base URL.
    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }
}

impl HubTransport for UreqTransport {
    fn get(&self, path: &str) -> Result<Value, String> {
        let response = self
            .agent
            .get(&self.url(path))
            .call()
            .map_err(|e| format!("GET {path}: {e}"))?;
        response
            .into_json::<Value>()
            .map_err(|e| format!("GET {path}: bad JSON: {e}"))
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        let response = self
            .agent
            .post(&self.url(path))
            .send_json(body.clone())
            .map_err(|e| format!("POST {path}: {e}"))?;
        response
            .into_json::<Value>()
            .map_err(|e| format!("POST {path}: bad JSON: {e}"))
    }
}
