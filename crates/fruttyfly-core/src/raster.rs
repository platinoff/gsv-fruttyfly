//! Bounded spike raster - the rolling recent activity of every neuron.
//!
//! The lab draws it, tests read it, and the wasm build exposes it through the
//! state JSON. It is a ring buffer on purpose: a fly running for hours must
//! not grow memory without bound.

use std::collections::VecDeque;

/// Fixed-capacity ring of spike vectors.
#[derive(Debug, Clone, PartialEq)]
pub struct SpikeRaster {
    capacity: usize,
    rows: VecDeque<Vec<bool>>,
}

impl SpikeRaster {
    /// Raster keeping at most `capacity` steps.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            rows: VecDeque::new(),
        }
    }

    /// Maximum number of steps kept.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Steps currently kept.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// True when nothing has been recorded yet.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Append one step, dropping the oldest when full.
    pub fn record(&mut self, spikes: &[bool]) {
        self.rows.push_back(spikes.to_vec());
        while self.rows.len() > self.capacity {
            self.rows.pop_front();
        }
    }

    /// Oldest-to-newest rows.
    pub fn rows(&self) -> impl Iterator<Item = &[bool]> {
        self.rows.iter().map(Vec::as_slice)
    }

    /// Most recent step.
    pub fn latest(&self) -> Option<&[bool]> {
        self.rows.back().map(Vec::as_slice)
    }

    /// Firing rate of one neuron over the kept window.
    pub fn rate(&self, neuron: usize) -> f32 {
        if self.rows.is_empty() {
            return 0.0;
        }
        let hits = self
            .rows
            .iter()
            .filter(|r| r.get(neuron).copied().unwrap_or(false))
            .count();
        hits as f32 / self.rows.len() as f32
    }

    /// Total spikes over the kept window.
    pub fn spike_count(&self) -> usize {
        self.rows
            .iter()
            .map(|r| r.iter().filter(|s| **s).count())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_stays_bounded() {
        let mut r = SpikeRaster::new(3);
        for _ in 0..10 {
            r.record(&[true, false]);
        }
        assert_eq!(r.len(), 3);
        assert_eq!(r.capacity(), 3);
    }

    #[test]
    fn zero_capacity_is_clamped_to_one() {
        let r = SpikeRaster::new(0);
        assert_eq!(r.capacity(), 1);
    }

    #[test]
    fn latest_is_the_newest_row() {
        let mut r = SpikeRaster::new(2);
        assert!(r.latest().is_none());
        r.record(&[true, false]);
        r.record(&[false, true]);
        assert_eq!(r.latest(), Some(&[false, true][..]));
    }

    #[test]
    fn rate_counts_over_the_window() {
        let mut r = SpikeRaster::new(4);
        r.record(&[true]);
        r.record(&[false]);
        assert!((r.rate(0) - 0.5).abs() < 1e-6);
        assert_eq!(r.rate(7), 0.0);
    }

    #[test]
    fn spike_count_sums_all_rows() {
        let mut r = SpikeRaster::new(4);
        r.record(&[true, true]);
        r.record(&[true, false]);
        assert_eq!(r.spike_count(), 3);
        assert_eq!(SpikeRaster::new(4).spike_count(), 0);
    }
}
