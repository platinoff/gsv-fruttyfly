//! Deterministic small RNG (xorshift64*).
//!
//! The organism must be reproducible from a seed alone - same seed, same
//! wiring, same spikes, same learning curve - so the crate cannot depend on
//! an OS entropy source. This is intentionally not cryptographic.

/// Small deterministic RNG.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// New RNG for `seed`; zero is remapped because xorshift has a zero fixed point.
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    /// Restore an RNG from an exact internal state (checkpoints).
    pub fn from_state(state: u64) -> Self {
        Self { state }
    }

    /// Exact internal state (checkpoints round-trip through this).
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Next raw 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform `f32` in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform index in `0..n` (`0` when `n == 0`).
    pub fn range_usize(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..64 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        assert_ne!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn floats_stay_in_unit_interval() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            let v = rng.next_f32();
            assert!((0.0..1.0).contains(&v), "v={v}");
        }
    }

    #[test]
    fn range_is_bounded_and_zero_safe() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            assert!(rng.range_usize(5) < 5);
        }
        assert_eq!(rng.range_usize(0), 0);
    }

    #[test]
    fn state_roundtrip_resumes_sequence() {
        let mut a = Rng::new(99);
        a.next_u64();
        let saved = a.state();
        let expected = a.next_u64();
        let mut b = Rng::from_state(saved);
        assert_eq!(b.next_u64(), expected);
    }
}
