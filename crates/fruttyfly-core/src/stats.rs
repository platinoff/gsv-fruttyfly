//! Rolling counters and the learning curve the lab draws.

use serde::{Deserialize, Serialize};

/// Bounded reward window plus lifetime totals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Most recent rewards, oldest first.
    pub rewards: Vec<f32>,
    /// Window capacity.
    pub window: usize,
    /// Lifetime reward.
    pub total_reward: f32,
    /// Meals eaten.
    pub meals: u32,
    /// Lifetime spikes.
    pub spikes: u64,
    /// Ticks simulated.
    pub ticks: u64,
}

impl Stats {
    /// Empty stats with a reward window of `window` ticks.
    pub fn new(window: usize) -> Self {
        Self {
            rewards: Vec::new(),
            window: window.max(1),
            total_reward: 0.0,
            meals: 0,
            spikes: 0,
            ticks: 0,
        }
    }

    /// Record one tick.
    pub fn push(&mut self, reward: f32, spikes: usize) {
        self.total_reward += reward;
        self.spikes = self.spikes.saturating_add(spikes as u64);
        self.ticks = self.ticks.saturating_add(1);
        if reward > 0.0 {
            self.meals = self.meals.saturating_add(1);
        }
        self.rewards.push(reward);
        if self.rewards.len() > self.window {
            let drop = self.rewards.len() - self.window;
            self.rewards.drain(0..drop);
        }
    }

    /// Mean reward in the current window.
    pub fn mean_window(&self) -> f32 {
        if self.rewards.is_empty() {
            return 0.0;
        }
        self.rewards.iter().sum::<f32>() / self.rewards.len() as f32
    }

    /// The window collapsed into `buckets` means - the learning curve.
    pub fn learning_curve(&self, buckets: usize) -> Vec<f32> {
        let buckets = buckets.max(1);
        if self.rewards.is_empty() {
            return vec![0.0; buckets];
        }
        let per = self.rewards.len().div_ceil(buckets).max(1);
        let mut out = Vec::with_capacity(buckets);
        for chunk in self.rewards.chunks(per) {
            out.push(chunk.iter().sum::<f32>() / chunk.len() as f32);
        }
        out.resize(buckets, 0.0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_stays_bounded() {
        let mut s = Stats::new(5);
        for i in 0..20 {
            s.push(i as f32, 1);
        }
        assert_eq!(s.rewards.len(), 5);
        assert_eq!(s.ticks, 20);
        assert_eq!(s.spikes, 20);
    }

    #[test]
    fn meals_count_positive_rewards() {
        let mut s = Stats::new(10);
        s.push(0.0, 0);
        s.push(0.2, 0);
        s.push(0.0, 0);
        assert_eq!(s.meals, 1);
        assert!((s.total_reward - 0.2).abs() < 1e-6);
    }

    #[test]
    fn mean_window_is_the_window_mean() {
        let mut s = Stats::new(4);
        s.push(1.0, 0);
        s.push(0.0, 0);
        assert!((s.mean_window() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn learning_curve_has_requested_shape() {
        let mut s = Stats::new(100);
        for i in 0..50 {
            s.push(i as f32, 0);
        }
        let curve = s.learning_curve(10);
        assert_eq!(curve.len(), 10);
        assert!(curve.iter().all(|v| v.is_finite()));
        // later buckets average higher rewards
        assert!(curve[9] > curve[0]);
    }
}
