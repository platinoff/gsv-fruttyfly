//! Probe-op executor for the mesh worker.
//!
//! The fly peer is a real mesh participant only if it can *execute* a task it
//! claims, not just enqueue one. This module implements the light probe ops
//! (the ones an unproven peer is offered before heavyweight work) with plain
//! Rust and returns the result envelope the hub expects.
//!
//! Honesty: the hub does not re-verify `matmul64`, so the fly computes the
//! same matrices the browser page uses and reports the error between its f32
//! accumulation and an f64 reference - a real, if small, error estimate.

use std::time::Instant;

use serde_json::{json, Value};

/// Dense 64x64 matmul, the `matmul64` probe geometry.
pub const MATMUL_N: usize = 64;

/// FLOPs of one probe iteration (2 * N^3 for a square matmul).
pub fn op_flops(op: &str) -> u64 {
    match op {
        "matmul64" => 2 * (MATMUL_N as u64).pow(3),
        _ => 0,
    }
}

/// A and B exactly as the browser page builds them, so the workload is the
/// same one the proven peers run.
fn matmul_inputs() -> (Vec<f32>, Vec<f32>) {
    let n = MATMUL_N * MATMUL_N;
    let a = (0..n).map(|i| ((i % 7) + 1) as f32).collect();
    let b = (0..n).map(|i| (((i * 3) % 5) + 1) as f32).collect();
    (a, b)
}

/// Max |f32 sum - f64 sum| over the 64x64 product.
pub fn matmul64_err() -> f64 {
    let n = MATMUL_N;
    let (a, b) = matmul_inputs();
    let mut max_err = 0.0f64;
    for y in 0..n {
        for x in 0..n {
            let mut acc32 = 0.0f32;
            let mut acc64 = 0.0f64;
            for k in 0..n {
                let p = a[y * n + k] * b[k * n + x];
                acc32 += p;
                acc64 += p as f64;
            }
            let e = (acc32 as f64 - acc64).abs();
            if e > max_err {
                max_err = e;
            }
        }
    }
    max_err
}

/// Execute one claimed probe task and build the `task/result` body.
///
/// Unknown or heavyweight ops are an error: the fly must not post a bogus
/// `ok` for work it did not run.
pub fn probe_result(task: &Value, peer_id: u64) -> Result<Value, String> {
    let task_id = task
        .get("task_id")
        .and_then(Value::as_str)
        .ok_or("task without task_id")?;
    let op = task.get("op").and_then(Value::as_str).unwrap_or("");
    let iters = task
        .get("iters")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1);
    let started = Instant::now();
    let max_err = match op {
        "matmul64" => matmul64_err(),
        other => return Err(format!("probe op `{other}` is not implemented by the fly")),
    };
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let flops = op_flops(op) * iters;
    let mflops = flops as f64 / (elapsed_ms.max(1e-9) / 1000.0) / 1e6;
    Ok(json!({
        "peer_id": peer_id,
        "task_id": task_id,
        "op": op,
        "ok": max_err < 1e-2,
        "elapsed_ms": elapsed_ms,
        "max_err": max_err,
        "iters": iters,
        "mflops": mflops,
        "ops_per_sec": 1000.0 / elapsed_ms.max(1e-9),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matmul64_error_is_small_but_measured() {
        let e = matmul64_err();
        assert!(e.is_finite(), "e={e}");
        assert!(e < 1e-2, "f32 accumulation error too large: {e}");
        // The input is deterministic, so the measurement is too.
        assert_eq!(e, matmul64_err());
    }

    #[test]
    fn probe_result_fills_the_hub_envelope() {
        let task = json!({ "task_id": "mt-1", "op": "matmul64", "iters": 2 });
        let r = probe_result(&task, 46).unwrap();
        assert_eq!(r["peer_id"], 46);
        assert_eq!(r["task_id"], "mt-1");
        assert_eq!(r["op"], "matmul64");
        assert_eq!(r["ok"], true);
        assert_eq!(r["iters"], 2);
        assert!(r["elapsed_ms"].as_f64().unwrap() >= 0.0);
        assert!(r["mflops"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn probe_result_refuses_unknown_ops() {
        let task = json!({ "task_id": "mt-2", "op": "weights_matvec" });
        let err = probe_result(&task, 1).unwrap_err();
        assert!(err.contains("weights_matvec"), "{err}");
        assert!(probe_result(&json!({ "op": "matmul64" }), 1).is_err());
    }

    #[test]
    fn op_flops_is_the_square_matmul() {
        assert_eq!(op_flops("matmul64"), 524_288);
        assert_eq!(op_flops("nope"), 0);
    }
}
