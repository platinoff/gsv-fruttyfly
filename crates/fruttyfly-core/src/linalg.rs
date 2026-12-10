//! Dense linear-algebra helpers shared by the brain and the mesh backend.
//!
//! The KC->MBON slab is small (8x64) but it is the one place where the fly's
//! *learned* weights leave the box: the mesh lane ships the same numbers to a
//! peer, and the local reference must be the same math the peer runs.

/// Row-major dense matrix-vector product: `y[r] = sum_c w[r*cols + c] * x[c]`.
///
/// Panics on a shape mismatch - a silent zero row would hide a wiring bug.
pub fn dense_matvec(w: &[f32], rows: usize, cols: usize, x: &[f32]) -> Vec<f32> {
    assert_eq!(w.len(), rows * cols, "weight matrix shape");
    assert_eq!(x.len(), cols, "input vector shape");
    let mut y = vec![0.0f32; rows];
    for (r, out) in y.iter_mut().enumerate() {
        let row = &w[r * cols..(r + 1) * cols];
        *out = row.iter().zip(x).map(|(a, b)| a * b).sum();
    }
    y
}

/// Largest absolute difference between two vectors (`inf` on length mismatch).
pub fn max_abs_diff(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return f32::INFINITY;
    }
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matvec_is_row_major() {
        // 2x3 identity-ish matrix.
        let w = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let y = dense_matvec(&w, 2, 3, &[1.0, 0.0, -1.0]);
        assert_eq!(y, vec![-2.0, -2.0]);
    }

    #[test]
    fn matvec_rejects_shape_mismatch() {
        let r = std::panic::catch_unwind(|| dense_matvec(&[1.0, 2.0], 1, 3, &[1.0, 0.0, 0.0]));
        assert!(r.is_err());
        let r = std::panic::catch_unwind(|| dense_matvec(&[1.0, 2.0, 3.0], 1, 3, &[1.0]));
        assert!(r.is_err());
    }

    #[test]
    fn max_abs_diff_is_honest_about_length() {
        assert_eq!(max_abs_diff(&[1.0, -2.0], &[1.5, -2.0]), 0.5);
        assert_eq!(max_abs_diff(&[0.0], &[0.0, 1.0]), f32::INFINITY);
        assert_eq!(max_abs_diff(&[], &[]), 0.0);
    }
}
