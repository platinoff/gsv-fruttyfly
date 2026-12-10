//! The fly's small world: food patches that smell, and get eaten.
//!
//! Odour is a smooth Gaussian plume per food patch, so the fly's antennae
//! receive a gradient it can actually follow. Nothing here is random at
//! runtime: a seeded world is fully reproducible.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;

/// Plume width of one food patch.
pub const ODOR_SIGMA: f32 = 0.35;
/// Radius at which the fly can eat.
pub const EAT_RADIUS: f32 = 0.07;

/// One food patch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Food {
    pub x: f32,
    pub y: f32,
    /// Remaining food `0..=1`.
    pub amount: f32,
    /// Which odour channel this patch emits.
    pub odor: usize,
}

/// Bounded arena with food patches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub half_extent: f32,
    pub odor_channels: usize,
    pub food: Vec<Food>,
}

impl World {
    /// Empty world.
    pub fn new(half_extent: f32, odor_channels: usize) -> Self {
        Self {
            half_extent,
            odor_channels: odor_channels.max(1),
            food: Vec::new(),
        }
    }

    /// World with `n_food` random patches (deterministic for a seed).
    pub fn seeded(half_extent: f32, odor_channels: usize, n_food: usize, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut world = Self::new(half_extent, odor_channels);
        for i in 0..n_food {
            world.food.push(Food {
                x: (rng.next_f32() * 2.0 - 1.0) * half_extent * 0.8,
                y: (rng.next_f32() * 2.0 - 1.0) * half_extent * 0.8,
                amount: 1.0,
                odor: i % world.odor_channels,
            });
        }
        world
    }

    /// Odour vector sampled at `(x, y)` - one channel per odour type.
    pub fn odor_at(&self, x: f32, y: f32) -> Vec<f32> {
        let mut out = vec![0.0f32; self.odor_channels];
        for f in &self.food {
            if f.amount <= 0.0 {
                continue;
            }
            let d2 = (x - f.x).powi(2) + (y - f.y).powi(2);
            let plume = (-d2 / (2.0 * ODOR_SIGMA * ODOR_SIGMA)).exp() * f.amount;
            out[f.odor % self.odor_channels] += plume;
        }
        out
    }

    /// Eat at `(x, y)`: returns the reward (0 when nothing is in range) and
    /// shrinks the patch.
    pub fn eat(&mut self, x: f32, y: f32, radius: f32) -> f32 {
        let mut reward = 0.0;
        for f in &mut self.food {
            if f.amount <= 0.0 {
                continue;
            }
            let d = ((x - f.x).powi(2) + (y - f.y).powi(2)).sqrt();
            if d <= radius.max(EAT_RADIUS) {
                let bite = f.amount.min(0.25);
                f.amount -= bite;
                reward += bite;
            }
        }
        reward
    }

    /// Total food left.
    pub fn remaining(&self) -> f32 {
        self.food.iter().map(|f| f.amount).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odor_is_stronger_near_food() {
        let mut w = World::new(1.0, 1);
        w.food.push(Food {
            x: 0.5,
            y: 0.0,
            amount: 1.0,
            odor: 0,
        });
        let near = w.odor_at(0.5, 0.0)[0];
        let far = w.odor_at(-0.5, 0.0)[0];
        assert!(near > far, "near={near} far={far}");
        assert!(near > 0.9);
    }

    #[test]
    fn odor_channels_are_separate() {
        let mut w = World::new(1.0, 3);
        w.food.push(Food {
            x: 0.0,
            y: 0.0,
            amount: 1.0,
            odor: 2,
        });
        let o = w.odor_at(0.0, 0.0);
        assert_eq!(o.len(), 3);
        assert!(o[2] > 0.9);
        assert!(o[0] < 1e-6 && o[1] < 1e-6);
    }

    #[test]
    fn eating_reduces_amount_and_returns_reward() {
        let mut w = World::new(1.0, 1);
        w.food.push(Food {
            x: 0.0,
            y: 0.0,
            amount: 1.0,
            odor: 0,
        });
        let r = w.eat(0.01, 0.0, EAT_RADIUS);
        assert!(r > 0.0);
        assert!(w.food[0].amount < 1.0);
    }

    #[test]
    fn no_reward_far_away() {
        let mut w = World::new(1.0, 1);
        w.food.push(Food {
            x: 0.9,
            y: 0.9,
            amount: 1.0,
            odor: 0,
        });
        assert_eq!(w.eat(-0.9, -0.9, EAT_RADIUS), 0.0);
    }

    #[test]
    fn seeded_world_is_deterministic() {
        let a = World::seeded(1.0, 2, 5, 11);
        let b = World::seeded(1.0, 2, 5, 11);
        assert_eq!(a, b);
        let c = World::seeded(1.0, 2, 5, 12);
        assert_ne!(a, c);
    }

    #[test]
    fn depleted_food_stops_smelling() {
        let mut w = World::new(1.0, 1);
        w.food.push(Food {
            x: 0.0,
            y: 0.0,
            amount: 0.0,
            odor: 0,
        });
        assert_eq!(w.odor_at(0.0, 0.0)[0], 0.0);
    }
}
