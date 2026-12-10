//! Pure wire helpers: request bodies and byte-level weight handling.
//!
//! The hub stores weight chunks content-addressed by SHA-256, so the fly can
//! pre-compute chunk ids locally, upload only what is missing, and register a
//! tensor that maps to exactly the bytes it trained.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// Default weight chunk size (bytes) - small enough for the hub's 16 MiB POST
/// cap after base64 inflation, large enough to keep request counts sane.
pub const DEFAULT_CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// Body for `POST /api/wgpu/peer/join`.
pub fn join_body(
    adapter: &str,
    ua: &str,
    device_class: &str,
    cores: u64,
    device_memory: u64,
) -> Value {
    json!({
        "adapter": adapter,
        "ua": ua,
        "device_class": device_class,
        "cores": cores,
        "device_memory": device_memory,
    })
}

/// Body for `POST /api/wgpu/task/enqueue` of a `weights_matvec` task.
pub fn weights_matvec_body(tensor: &str, shards: usize, x: &[f32]) -> Value {
    json!({
        "op": "weights_matvec",
        "tensor": tensor,
        "shards": shards.max(1),
        "x": x,
    })
}

/// Body for `POST /api/wgpu/task/enqueue` of a multi-tensor
/// `weights_matvec_block` task (MB-2: the distributed forward ships several
/// population slabs in one group).
pub fn weights_matvec_block_body(items: &[(&str, &[f32])], shards: usize) -> Value {
    json!({
        "op": "weights_matvec_block",
        "shards": shards.max(1),
        "items": items
            .iter()
            .map(|(tensor, x)| json!({ "tensor": tensor, "x": x }))
            .collect::<Vec<_>>(),
    })
}

/// Body for `POST /api/wgpu/weights/register_tensor`.
pub fn register_tensor_body(name: &str, dims: &[u64], chunks: &[String]) -> Value {
    json!({
        "tensor": name,
        "dims": dims,
        "chunks": chunks,
    })
}

/// Body for `POST /api/wgpu/weights/chunk`.
pub fn chunk_body(bytes: &[u8]) -> Value {
    use base64::Engine as _;
    json!({
        "data_b64": base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// F32 slice -> little-endian bytes (the hub's reference math is f32).
pub fn f32_le_bytes(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Little-endian bytes -> F32 slice (`None` on a non-multiple-of-4 length).
pub fn f32_from_le_bytes(bytes: &[u8]) -> Option<Vec<f32>> {
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    Some(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect(),
    )
}

/// Split bytes into consecutive chunks of at most `chunk_size`.
pub fn chunk_slices(bytes: &[u8], chunk_size: usize) -> Vec<&[u8]> {
    let size = chunk_size.max(1);
    bytes.chunks(size).collect()
}

/// Lowercase SHA-256 hex - the hub's content address for a chunk.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_bytes_roundtrip() {
        let v = vec![0.0, 1.5, -2.25, f32::MAX];
        let bytes = f32_le_bytes(&v);
        assert_eq!(bytes.len(), v.len() * 4);
        assert_eq!(f32_from_le_bytes(&bytes), Some(v));
    }

    #[test]
    fn f32_from_bad_length_is_none() {
        assert_eq!(f32_from_le_bytes(&[1, 2, 3]), None);
    }

    #[test]
    fn chunking_covers_every_byte() {
        let data: Vec<u8> = (0..=255).collect();
        let chunks = chunk_slices(&data, 100);
        assert_eq!(chunks.len(), 3);
        let joined: Vec<u8> = chunks.iter().flat_map(|c| c.iter().copied()).collect();
        assert_eq!(joined, data);
        assert!(chunks.iter().all(|c| c.len() <= 100));
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn chunk_ids_are_content_addressed() {
        let a = sha256_hex(b"fruttyfly");
        let b = sha256_hex(b"fruttyfly");
        let c = sha256_hex(b"fruttyfly!");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
    }

    #[test]
    fn join_body_carries_identity_fields() {
        let b = join_body("fruttyfly-sim", "gsv-fruttyfly/0.1", "fruttyfly-sim", 8, 16);
        assert_eq!(b["device_class"], "fruttyfly-sim");
        assert_eq!(b["cores"], 8);
        assert_eq!(b["device_memory"], 16);
    }

    #[test]
    fn matvec_body_uses_hub_op_name() {
        let b = weights_matvec_body("fruttyfly.kc_mbon", 4, &[1.0, 0.0]);
        assert_eq!(b["op"], "weights_matvec");
        assert_eq!(b["shards"], 4);
        assert_eq!(b["tensor"], "fruttyfly.kc_mbon");
        assert_eq!(b["x"][0], 1.0);
        // shards are clamped to at least one
        assert_eq!(weights_matvec_body("t", 0, &[1.0])["shards"], 1);
    }

    #[test]
    fn block_body_carries_every_item() {
        let x = [0.5f32, 1.0];
        let b = weights_matvec_block_body(&[("fruttyfly.kc_mbon", &x), ("fruttyfly.other", &x)], 2);
        assert_eq!(b["op"], "weights_matvec_block");
        assert_eq!(b["shards"], 2);
        let items = b["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["tensor"], "fruttyfly.kc_mbon");
        assert_eq!(items[0]["x"][1], 1.0);
        assert_eq!(weights_matvec_block_body(&[], 0)["shards"], 1);
    }

    #[test]
    fn chunk_body_is_base64() {
        use base64::Engine as _;
        let b = chunk_body(b"hello");
        let s = b["data_b64"].as_str().unwrap();
        assert_eq!(
            base64::engine::general_purpose::STANDARD.decode(s).unwrap(),
            b"hello"
        );
    }
}
