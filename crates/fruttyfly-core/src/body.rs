//! The fly body: a point mass with heading inside a bounded 2D arena.
//!
//! This is deliberately the simplest body that still closes the
//! sense -> brain -> motor -> world loop. Legs, wings and 3D pose belong to a
//! later band; every number here feeds the tick report, so the web lab can
//! draw the whole loop without guessing.

use serde::{Deserialize, Serialize};

/// Arena half-extent in world units (the arena is `[-ARENA, ARENA]^2`).
pub const ARENA_HALF: f32 = 1.0;
/// Top speed (world units per second).
pub const MAX_SPEED: f32 = 0.6;
/// Turn rate (radians per second at full turn command).
pub const TURN_RATE: f32 = 3.0;

/// Motor command produced by the brain for one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MotorCommand {
    /// Forward drive `0..=1`.
    pub forward: f32,
    /// Turn drive `-1..=1` (positive = counter-clockwise).
    pub turn: f32,
}

/// Position, heading and energy of the fly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub x: f32,
    pub y: f32,
    /// Heading in radians; `0` points along `+x`.
    pub heading: f32,
    /// Metabolic budget `0..=1` (drains with movement, refilled by food).
    pub energy: f32,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            heading: 0.0,
            energy: 1.0,
        }
    }
}

/// Normalize an angle into `(-PI, PI]`.
pub fn wrap_angle(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let mut w = a % TAU;
    if w > PI {
        w -= TAU;
    } else if w <= -PI {
        w += TAU;
    }
    w
}

impl Body {
    /// Integrate one tick of motor command over `dt` seconds.
    pub fn step(&mut self, motor: MotorCommand, dt: f32) {
        use std::f32::consts::PI;
        let dt = dt.max(0.0);
        let forward = motor.forward.clamp(0.0, 1.0);
        let turn = motor.turn.clamp(-1.0, 1.0);
        self.heading = wrap_angle(self.heading + turn * TURN_RATE * dt);
        let speed = forward * MAX_SPEED;
        let nx = self.x + speed * self.heading.cos() * dt;
        let ny = self.y + speed * self.heading.sin() * dt;
        let hit_x = nx.abs() > ARENA_HALF;
        let hit_y = ny.abs() > ARENA_HALF;
        self.x = nx.clamp(-ARENA_HALF, ARENA_HALF);
        self.y = ny.clamp(-ARENA_HALF, ARENA_HALF);
        // Wall reflex: a real fly turns away when its antennae touch a wall.
        // Mirroring the heading is the smallest version - without it the fly
        // grinds along the boundary while its heading keeps pointing outward.
        if hit_x && hit_y {
            self.heading = wrap_angle(self.heading + PI);
        } else if hit_x {
            self.heading = wrap_angle(PI - self.heading);
        } else if hit_y {
            self.heading = wrap_angle(-self.heading);
        }
        self.energy = (self.energy - 0.002 * forward * dt).clamp(0.0, 1.0);
    }

    /// Replenish energy after a meal.
    pub fn eat(&mut self, amount: f32) {
        self.energy = (self.energy + amount).clamp(0.0, 1.0);
    }

    /// Euclidean distance to a point.
    pub fn distance_to(&self, x: f32, y: f32) -> f32 {
        ((self.x - x).powi(2) + (self.y - y).powi(2)).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_moves_along_heading() {
        let mut b = Body::default();
        b.step(
            MotorCommand {
                forward: 1.0,
                turn: 0.0,
            },
            0.5,
        );
        assert!(b.x > 0.0, "x={}", b.x);
        assert!(b.y.abs() < 1e-6, "y={}", b.y);
    }

    #[test]
    fn turning_changes_heading() {
        let mut b = Body::default();
        b.step(
            MotorCommand {
                forward: 0.0,
                turn: 1.0,
            },
            0.5,
        );
        assert!(b.heading > 0.0);
    }

    #[test]
    fn position_stays_inside_arena() {
        let mut b = Body::default();
        for _ in 0..10_000 {
            b.step(
                MotorCommand {
                    forward: 1.0,
                    turn: 0.3,
                },
                0.1,
            );
            assert!(b.x.abs() <= ARENA_HALF + 1e-6);
            assert!(b.y.abs() <= ARENA_HALF + 1e-6);
        }
    }

    #[test]
    fn movement_drains_energy_and_food_refills_it() {
        let mut b = Body::default();
        for _ in 0..100 {
            b.step(
                MotorCommand {
                    forward: 1.0,
                    turn: 0.0,
                },
                1.0,
            );
        }
        assert!(b.energy < 1.0);
        let before = b.energy;
        b.eat(0.5);
        assert!(b.energy > before);
    }

    #[test]
    fn wall_reflex_turns_the_fly_away() {
        let mut b = Body {
            x: ARENA_HALF,
            y: 0.0,
            heading: 0.0,
            energy: 1.0,
        };
        b.step(
            MotorCommand {
                forward: 1.0,
                turn: 0.0,
            },
            0.1,
        );
        // Heading was +x into the wall; it must now point back inside.
        assert!(b.heading.cos() < 0.0, "heading {}", b.heading);
        let before = b.x;
        b.step(
            MotorCommand {
                forward: 1.0,
                turn: 0.0,
            },
            0.1,
        );
        assert!(b.x < before, "fly did not leave the wall: x={}", b.x);
    }

    #[test]
    fn wall_reflex_handles_corners() {
        let mut b = Body {
            x: ARENA_HALF,
            y: ARENA_HALF,
            heading: std::f32::consts::FRAC_PI_4,
            energy: 1.0,
        };
        b.step(
            MotorCommand {
                forward: 1.0,
                turn: 0.0,
            },
            0.1,
        );
        assert!(
            b.heading.cos() < 0.0 && b.heading.sin() < 0.0,
            "h={}",
            b.heading
        );
        assert!(b.x.abs() <= ARENA_HALF && b.y.abs() <= ARENA_HALF);
    }

    #[test]
    fn wrap_angle_is_bounded() {
        for a in [-10.0, -3.2, 0.0, 3.2, 10.0] {
            let w = wrap_angle(a);
            assert!(
                (-std::f32::consts::PI..=std::f32::consts::PI).contains(&w),
                "w={w}"
            );
        }
    }
}
