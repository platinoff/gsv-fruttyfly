//! Matched-pairs learning benchmark: does synaptic plasticity actually help?
//!
//! For each seed the same fly runs twice - once learning, once with
//! plasticity frozen - so world, wiring and exploration noise are identical.
//! The verdict is allowed to be "no clear effect": that is a result, not a
//! failure.

use serde::{Deserialize, Serialize};

use crate::organism::Organism;

/// Result of a matched-pairs learning benchmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LearningBenchmark {
    pub seeds: u32,
    pub ticks: u64,
    pub trained_reward: f32,
    pub control_reward: f32,
    pub trained_meals: u32,
    pub control_meals: u32,
    pub trained_weight_drift: f32,
    pub control_weight_drift: f32,
    pub verdict: String,
}

impl LearningBenchmark {
    /// Learning is measurably ahead of the frozen control (more than 5%).
    pub fn learning_helps(&self) -> bool {
        self.trained_reward > self.control_reward * 1.05
    }
}

fn drift(org: &Organism) -> f32 {
    let w = &org.brain.kc_mbon;
    if w.is_empty() {
        return 0.0;
    }
    w.iter().map(|v| (v - 2.0).abs()).sum::<f32>() / w.len() as f32
}

/// Run `seeds` matched pairs (learning on vs off) over `ticks` each.
pub fn run_learning_benchmark(seeds: u32, ticks: u64) -> LearningBenchmark {
    let n = seeds.max(1);
    let mut trained_reward = 0.0f32;
    let mut control_reward = 0.0f32;
    let mut trained_meals = 0u32;
    let mut control_meals = 0u32;
    let mut trained_drift = 0.0f32;
    let mut control_drift = 0.0f32;
    for seed in 0..n as u64 {
        let mut trained = Organism::new(seed);
        let _ = trained.run(ticks);
        let mut control = Organism::new(seed);
        control.learning_enabled = false;
        let _ = control.run(ticks);
        trained_reward += trained.stats.total_reward;
        control_reward += control.stats.total_reward;
        trained_meals += trained.stats.meals;
        control_meals += control.stats.meals;
        trained_drift += drift(&trained);
        control_drift += drift(&control);
    }
    let nf = n as f32;
    let trained_reward = trained_reward / nf;
    let control_reward = control_reward / nf;
    let verdict = if trained_reward > control_reward * 1.05 {
        "learning helps"
    } else if control_reward > trained_reward * 1.05 {
        "control ahead"
    } else {
        "no clear effect"
    };
    LearningBenchmark {
        seeds: n,
        ticks,
        trained_reward,
        control_reward,
        trained_meals,
        control_meals,
        trained_weight_drift: trained_drift / nf,
        control_weight_drift: control_drift / nf,
        verdict: verdict.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_never_learns() {
        let b = run_learning_benchmark(1, 600);
        assert_eq!(b.control_weight_drift, 0.0);
    }

    #[test]
    fn benchmark_reports_the_requested_horizon() {
        let b = run_learning_benchmark(2, 300);
        assert_eq!(b.seeds, 2);
        assert_eq!(b.ticks, 300);
        assert!(b.trained_reward.is_finite() && b.control_reward.is_finite());
    }

    #[test]
    fn benchmark_is_deterministic() {
        assert_eq!(
            run_learning_benchmark(2, 400),
            run_learning_benchmark(2, 400)
        );
    }

    #[test]
    fn verdict_matches_the_numbers() {
        let mut b = LearningBenchmark {
            seeds: 1,
            ticks: 1,
            trained_reward: 2.0,
            control_reward: 1.0,
            trained_meals: 1,
            control_meals: 0,
            trained_weight_drift: 0.1,
            control_weight_drift: 0.0,
            verdict: String::new(),
        };
        assert!(b.learning_helps());
        b.trained_reward = 0.5;
        assert!(!b.learning_helps());
    }
}
