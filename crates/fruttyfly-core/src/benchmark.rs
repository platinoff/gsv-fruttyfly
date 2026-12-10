//! Matched-pairs learning benchmark: does synaptic plasticity actually help?
//!
//! For each seed the same fly runs twice - once learning, once with
//! plasticity frozen - so world, wiring and exploration noise are identical.
//! The verdict is allowed to be "no clear effect": that is a result, not a
//! failure.

use serde::{Deserialize, Serialize};

use crate::body::{Body, MotorCommand};
use crate::organism::{Organism, BODY_DT_S};
use crate::rng::Rng;
use crate::world::{World, EAT_RADIUS};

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

/// Episodes per arm and food density in the foraging benchmark.
pub const FORAGING_EPISODES: u32 = 10;

/// One food-density row of the foraging benchmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForagingRow {
    pub food: usize,
    pub trained_reward: f32,
    pub frozen_reward: f32,
    pub random_reward: f32,
    pub trained_meals: u32,
    pub frozen_meals: u32,
    pub random_meals: u32,
    /// Reward per episode, averaged over seeds - the reward curve.
    pub trained_curve: Vec<f32>,
    pub frozen_curve: Vec<f32>,
    pub random_curve: Vec<f32>,
    pub verdict: String,
}

/// Three-arm foraging benchmark across food densities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForagingBenchmark {
    pub seeds: u32,
    pub episodes: u32,
    pub ticks: u64,
    pub rows: Vec<ForagingRow>,
}

impl ForagingBenchmark {
    /// One verdict per row, in row order.
    pub fn verdicts(&self) -> Vec<&str> {
        self.rows.iter().map(|r| r.verdict.as_str()).collect()
    }
}

/// Honest three-way verdict for one row (5% band, same rule as the learning bench).
fn foraging_verdict(trained: f32, frozen: f32, random: f32) -> &'static str {
    let baseline = frozen.max(random);
    if trained > baseline * 1.05 {
        "learning leads"
    } else if baseline > trained * 1.05 {
        "baseline ahead"
    } else {
        "no clear effect"
    }
}

/// Deterministic world seed for one (seed, episode) pair.
fn world_seed(seed: u64, episode: u32) -> u64 {
    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(episode as u64)
}

/// Learning fly (or frozen control) across episodes, with a reward curve.
///
/// The brain and its learned weights persist between episodes; the world and
/// the body are reset, so each episode is a fresh foraging chance.
fn organism_arm(
    seed: u64,
    food: usize,
    episodes: u32,
    ticks: u64,
    learning: bool,
) -> (f32, u32, Vec<f32>) {
    let mut org = Organism::new(seed);
    org.learning_enabled = learning;
    let mut curve = Vec::with_capacity(episodes as usize);
    let mut last_reward = 0.0f32;
    for episode in 0..episodes {
        org.world = World::seeded(1.0, 2, food, world_seed(seed, episode));
        org.body = Body::default();
        for _ in 0..ticks {
            org.tick();
        }
        curve.push(org.stats.total_reward - last_reward);
        last_reward = org.stats.total_reward;
    }
    (org.stats.total_reward, org.stats.meals, curve)
}

/// Brainless random walk with the same body, world and episode schedule.
fn random_walk_arm(seed: u64, food: usize, episodes: u32, ticks: u64) -> (f32, u32, Vec<f32>) {
    let mut rng = Rng::new(seed ^ 0xA11C_E000);
    let mut reward = 0.0;
    let mut meals = 0;
    let mut curve = Vec::with_capacity(episodes as usize);
    for episode in 0..episodes {
        let mut world = World::seeded(1.0, 2, food, world_seed(seed, episode));
        let mut body = Body::default();
        let mut ep_reward = 0.0;
        for _ in 0..ticks {
            let motor = MotorCommand {
                forward: if rng.next_f32() < 0.7 { 1.0 } else { 0.0 },
                turn: (rng.next_f32() - 0.5) * 2.0,
            };
            body.step(motor, BODY_DT_S);
            let r = world.eat(body.x, body.y, EAT_RADIUS);
            if r > 0.0 {
                body.eat(r);
                reward += r;
                ep_reward += r;
                meals += 1;
            }
        }
        curve.push(ep_reward);
    }
    (reward, meals, curve)
}

/// Run the three-arm foraging benchmark over 1, 3 and 6 food patches.
///
/// Arms per seed: the learning fly, the same fly with plasticity frozen, and
/// a brainless random walk. Each arm runs `episodes` fresh worlds of `ticks`
/// ticks; reward is the mean per run, meals are totals over seeds, and the
/// curve is the per-episode reward. The verdict is per food density and is
/// allowed to say "no clear effect".
pub fn run_foraging_benchmark(seeds: u32, episodes: u32, ticks: u64) -> ForagingBenchmark {
    let n = seeds.max(1);
    let episodes = episodes.max(1);
    let ticks = ticks.max(1);
    let nf = n as f32;
    let mut rows = Vec::new();
    for food in [1usize, 3, 6] {
        let mut trained_reward = 0.0f32;
        let mut frozen_reward = 0.0f32;
        let mut random_reward = 0.0f32;
        let mut trained_meals = 0u32;
        let mut frozen_meals = 0u32;
        let mut random_meals = 0u32;
        let mut trained_curve = vec![0.0f32; episodes as usize];
        let mut frozen_curve = vec![0.0f32; episodes as usize];
        let mut random_curve = vec![0.0f32; episodes as usize];
        for seed in 0..n as u64 {
            let (tr, tm, tc) = organism_arm(seed, food, episodes, ticks, true);
            let (fr, fm, fc) = organism_arm(seed, food, episodes, ticks, false);
            let (rr, rm, rc) = random_walk_arm(seed, food, episodes, ticks);
            trained_reward += tr;
            frozen_reward += fr;
            random_reward += rr;
            trained_meals += tm;
            frozen_meals += fm;
            random_meals += rm;
            for i in 0..episodes as usize {
                trained_curve[i] += tc[i];
                frozen_curve[i] += fc[i];
                random_curve[i] += rc[i];
            }
        }
        let trained_reward = trained_reward / nf;
        let frozen_reward = frozen_reward / nf;
        let random_reward = random_reward / nf;
        for curve in [&mut trained_curve, &mut frozen_curve, &mut random_curve] {
            for v in curve.iter_mut() {
                *v /= nf;
            }
        }
        rows.push(ForagingRow {
            food,
            trained_reward,
            frozen_reward,
            random_reward,
            trained_meals,
            frozen_meals,
            random_meals,
            trained_curve,
            frozen_curve,
            random_curve,
            verdict: foraging_verdict(trained_reward, frozen_reward, random_reward).to_string(),
        });
    }
    ForagingBenchmark {
        seeds: n,
        episodes,
        ticks,
        rows,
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

    #[test]
    fn foraging_benchmark_covers_three_densities() {
        let b = run_foraging_benchmark(1, 2, 100);
        assert_eq!(b.seeds, 1);
        assert_eq!(b.episodes, 2);
        assert_eq!(b.ticks, 100);
        assert_eq!(b.rows.len(), 3);
        assert_eq!(
            b.rows.iter().map(|r| r.food).collect::<Vec<_>>(),
            vec![1, 3, 6]
        );
        let sum = |c: &[f32]| c.iter().sum::<f32>();
        for r in &b.rows {
            assert!(
                r.trained_reward.is_finite()
                    && r.frozen_reward.is_finite()
                    && r.random_reward.is_finite()
            );
            assert_eq!(r.trained_curve.len(), 2);
            assert_eq!(r.frozen_curve.len(), 2);
            assert_eq!(r.random_curve.len(), 2);
            assert!((sum(&r.trained_curve) - r.trained_reward).abs() < 1e-4);
            assert!((sum(&r.frozen_curve) - r.frozen_reward).abs() < 1e-4);
            assert!((sum(&r.random_curve) - r.random_reward).abs() < 1e-4);
        }
        assert_eq!(b.verdicts().len(), 3);
    }

    #[test]
    fn foraging_benchmark_is_deterministic() {
        assert_eq!(
            run_foraging_benchmark(1, 2, 100),
            run_foraging_benchmark(1, 2, 100)
        );
    }

    #[test]
    fn random_walk_arm_is_deterministic() {
        let a = random_walk_arm(3, 6, 2, 100);
        let b = random_walk_arm(3, 6, 2, 100);
        assert_eq!(a, b);
        assert!(a.0 >= 0.0);
        assert_eq!(a.2.len(), 2);
    }

    #[test]
    fn foraging_verdict_bands() {
        assert_eq!(foraging_verdict(1.2, 1.0, 0.9), "learning leads");
        assert_eq!(foraging_verdict(0.5, 1.0, 0.9), "baseline ahead");
        assert_eq!(foraging_verdict(1.0, 1.0, 0.9), "no clear effect");
    }
}
