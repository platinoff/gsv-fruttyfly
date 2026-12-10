//! The whole organism: brain + body + world + learning + GSV affordance policy.
//!
//! One [`Organism::tick`] is one brain step (1 ms of neural time) and one body
//! step (10 ms of world time). The mismatch is deliberate and documented: the
//! neural circuit needs millisecond resolution to produce spikes, the body does
//! not, and coupling them 1:1 keeps the loop cheap and deterministic.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::body::{Body, ARENA_HALF};
use crate::circuits::{BrainState, BrainTick, FlyBrain, MBON};
use crate::learning::{
    compartment_dopamine, Affordance, CapabilityPolicy, RewardBaseline, ThreeFactorRule,
};
use crate::rng::Rng;
use crate::stats::Stats;
use crate::world::{World, EAT_RADIUS};

/// World seconds per tick.
pub const BODY_DT_S: f32 = 0.01;
/// Checkpoint schema version.
pub const CHECKPOINT_VERSION: u32 = 2;

/// Observable result of one tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickReport {
    pub tick: u64,
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub energy: f32,
    pub reward: f32,
    pub dopamine: f32,
    pub kc_active: usize,
    pub spikes: usize,
    pub mbon: Vec<f32>,
    pub motor_forward: f32,
    pub motor_turn: f32,
    pub affordance: Affordance,
    pub changed_synapses: usize,
}

/// Aggregate of one training episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpisodeReport {
    pub ticks: u64,
    pub reward: f32,
    pub meals: u32,
    pub epsilon: f32,
    pub best_affordance: Affordance,
}

/// Serializable organism state.
///
/// Since v2 this is a full simulation state: membrane potentials, the last
/// spike vector, brain dopamine and the plasticity traces are stored too, so
/// a restored fly reproduces the next tick exactly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    pub seed: u64,
    pub tick: u64,
    pub kc_mbon: Vec<f32>,
    pub brain: BrainState,
    pub body: Body,
    pub world: World,
    pub rule: ThreeFactorRule,
    pub policy: CapabilityPolicy,
    pub baseline: RewardBaseline,
    pub stats: Stats,
    pub rng_state: u64,
    pub current_affordance: Affordance,
    pub learning_enabled: bool,
}

/// A digital fly living in a small world and wired to GSV affordances.
#[derive(Debug, Clone)]
pub struct Organism {
    pub seed: u64,
    pub brain: FlyBrain,
    pub body: Body,
    pub world: World,
    pub rule: ThreeFactorRule,
    pub policy: CapabilityPolicy,
    pub baseline: RewardBaseline,
    pub stats: Stats,
    pub rng: Rng,
    pub tick: u64,
    pub current_affordance: Affordance,
    /// When false, synaptic plasticity and eligibility updates are skipped
    /// (the control arm of the learning benchmark, and a lab toggle).
    pub learning_enabled: bool,
    /// Last dopamine delivered to each MBON compartment.
    pub dopamine_compartments: Vec<f32>,
}

impl Organism {
    /// Fresh fly for `seed`.
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xB0D7_0001);
        let policy = CapabilityPolicy::new(0.15);
        let current_affordance = Affordance::ALL[rng.range_usize(Affordance::ALL.len())];
        Self {
            seed,
            brain: FlyBrain::new(seed),
            body: Body::default(),
            world: World::seeded(1.0, 2, 3, seed),
            rule: ThreeFactorRule::new(crate::circuits::KENYON, crate::circuits::MBON),
            policy,
            baseline: RewardBaseline::new(0.05),
            stats: Stats::new(200),
            rng,
            tick: 0,
            current_affordance,
            learning_enabled: true,
            dopamine_compartments: vec![0.0; MBON],
        }
    }

    /// Advance one tick and report everything the lab needs.
    pub fn tick(&mut self) -> TickReport {
        // Sense -> brain.
        let odor = self.world.odor_at(self.body.x, self.body.y);
        self.brain.stimulate_odor(&odor);
        self.brain.stimulate_heading(self.body.heading);
        let brain_tick = self.brain.step();
        self.after_brain(brain_tick)
    }

    /// First half of a mesh tick: set this tick's stimuli and hand back the
    /// external drive plus the last spike vector - the inputs a peer shard
    /// needs. Nothing advances until [`Organism::complete_mesh_tick`].
    pub fn prepare_mesh_tick(&mut self) -> (Vec<f32>, Vec<f32>) {
        let odor = self.world.odor_at(self.body.x, self.body.y);
        self.brain.stimulate_odor(&odor);
        self.brain.stimulate_heading(self.body.heading);
        let external = self.brain.external_drive();
        let spikes = self
            .brain
            .net
            .last_spikes()
            .iter()
            .map(|s| f32::from(u8::from(*s)))
            .collect();
        (external, spikes)
    }

    /// Second half of a mesh tick: `currents` is the complete brain input for
    /// this tick (external drive included), e.g. assembled from mesh partials.
    /// Runs exactly the post-brain logic of [`Organism::tick`].
    pub fn complete_mesh_tick(&mut self, currents: Vec<f32>) -> TickReport {
        let brain_tick = self.brain.finish_step(currents);
        self.after_brain(brain_tick)
    }

    /// Everything a tick does after the brain produced its spikes.
    fn after_brain(&mut self, brain_tick: BrainTick) -> TickReport {
        // Brain -> body -> world. A real fly never walks perfectly straight:
        // spontaneous turning noise keeps exploration alive and makes the
        // trajectory depend on the seed even before valence kicks in.
        let mut motor = brain_tick.motor;
        motor.turn = (motor.turn + (self.rng.next_f32() - 0.5) * 0.8).clamp(-1.0, 1.0);
        // Chemotaxis reflex: steer toward the stronger odour side (sensory,
        // not mushroom-body learning).
        motor.turn = (motor.turn + self.chemotaxis_turn()).clamp(-1.0, 1.0);
        self.body.step(motor, BODY_DT_S);
        let reward = self.world.eat(self.body.x, self.body.y, EAT_RADIUS);
        if reward > 0.0 {
            self.body.eat(reward);
        }

        // Dopamine = reward prediction error, delivered per MBON compartment,
        // then the three-factor update.
        let dopamine = self.baseline.update(reward);
        self.brain.stimulate_reward(dopamine);
        let changed = if self.learning_enabled {
            self.rule
                .observe(&self.brain.kc_spikes, &self.brain.mbon_spikes);
            self.dopamine_compartments = compartment_dopamine(dopamine, &self.brain.mbon_spikes);
            let changed = self
                .rule
                .apply_compartments(&self.dopamine_compartments, &mut self.brain.kc_mbon)
                .expect("KC->MBON shapes are fixed by construction");
            self.brain.sync_plastic();
            changed
        } else {
            0
        };

        // GSV affordance bandit: re-pick periodically, reinforce on meals.
        if self.tick.is_multiple_of(20) {
            self.current_affordance = self.policy.choose(&mut self.rng);
        }
        if reward > 0.0 {
            self.policy.reinforce(self.current_affordance, reward);
        }

        self.stats.push(reward, brain_tick.spikes);
        self.tick += 1;
        TickReport {
            tick: self.tick,
            x: self.body.x,
            y: self.body.y,
            heading: self.body.heading,
            energy: self.body.energy,
            reward,
            dopamine,
            kc_active: brain_tick.kc_active,
            spikes: brain_tick.spikes,
            mbon: brain_tick.mbon,
            motor_forward: motor.forward,
            motor_turn: motor.turn,
            affordance: self.current_affordance,
            changed_synapses: changed,
        }
    }

    /// External sugar pulse (lab stimulus): drives the dopamine signal and
    /// reinforces the current GSV affordance, without a world meal.
    /// Returns the dopamine value that was applied.
    pub fn apply_reward(&mut self, reward: f32) -> f32 {
        let dopamine = self.baseline.update(reward);
        self.brain.stimulate_reward(dopamine);
        self.policy.reinforce(self.current_affordance, reward);
        dopamine
    }

    /// Odour sum sampled `dist` ahead of `angle` (clamped to the arena).
    fn odor_ahead(&self, angle: f32, dist: f32) -> f32 {
        let x = (self.body.x + angle.cos() * dist).clamp(-ARENA_HALF, ARENA_HALF);
        let y = (self.body.y + angle.sin() * dist).clamp(-ARENA_HALF, ARENA_HALF);
        self.world.odor_at(x, y).iter().sum()
    }

    /// Turn bias from comparing odour at the heading with left/right probes.
    ///
    /// This is a reflex (antennal comparison -> descending steering), not the
    /// learned mushroom-body path: it is what makes the fly seek food at all.
    fn chemotaxis_turn(&self) -> f32 {
        const PROBE: f32 = 0.15;
        const ANGLE: f32 = 0.6;
        let h = self.body.heading;
        let left = self.odor_ahead(h + ANGLE, PROBE);
        let right = self.odor_ahead(h - ANGLE, PROBE);
        ((left - right) * 3.0).clamp(-1.0, 1.0) * 0.6
    }

    /// Run `n` ticks and return the reports.
    pub fn run(&mut self, n: u64) -> Vec<TickReport> {
        (0..n).map(|_| self.tick()).collect()
    }

    /// One training episode: run, cool exploration, report.
    pub fn train_episode(&mut self, ticks: u64) -> EpisodeReport {
        let reward_before = self.stats.total_reward;
        let meals_before = self.stats.meals;
        let _ = self.run(ticks);
        let mut best = Affordance::ALL[0];
        for a in Affordance::ALL {
            if self.policy.value(a) > self.policy.value(best) {
                best = a;
            }
        }
        let report = EpisodeReport {
            ticks,
            reward: self.stats.total_reward - reward_before,
            meals: self.stats.meals - meals_before,
            epsilon: self.policy.epsilon(),
            best_affordance: best,
        };
        self.policy.decay_epsilon();
        report
    }

    /// Serializable snapshot of the learned state.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            version: CHECKPOINT_VERSION,
            seed: self.seed,
            tick: self.tick,
            kc_mbon: self.brain.kc_mbon.clone(),
            brain: self.brain.state_snapshot(),
            body: self.body,
            world: self.world.clone(),
            rule: self.rule.clone(),
            policy: self.policy.clone(),
            baseline: self.baseline,
            stats: self.stats.clone(),
            rng_state: self.rng.state(),
            current_affordance: self.current_affordance,
            learning_enabled: self.learning_enabled,
        }
    }

    /// Rebuild an organism from a checkpoint.
    pub fn restore(cp: &Checkpoint) -> Result<Self, String> {
        if cp.version != CHECKPOINT_VERSION {
            return Err(format!(
                "unsupported checkpoint version {} (expected {CHECKPOINT_VERSION})",
                cp.version
            ));
        }
        let mut org = Self::new(cp.seed);
        if cp.kc_mbon.len() != org.brain.kc_mbon.len() {
            return Err(format!(
                "checkpoint has {} plastic weights, circuit expects {}",
                cp.kc_mbon.len(),
                org.brain.kc_mbon.len()
            ));
        }
        org.brain.kc_mbon.clone_from(&cp.kc_mbon);
        org.brain.sync_plastic();
        if !org.brain.restore_state(&cp.brain) {
            return Err("checkpoint brain state does not match the circuit".to_string());
        }
        org.body = cp.body;
        org.world = cp.world.clone();
        org.rule = cp.rule.clone();
        org.policy = cp.policy.clone();
        org.baseline = cp.baseline;
        org.stats = cp.stats.clone();
        org.rng = Rng::from_state(cp.rng_state);
        org.tick = cp.tick;
        org.current_affordance = cp.current_affordance;
        org.learning_enabled = cp.learning_enabled;
        Ok(org)
    }

    /// Write a checkpoint as pretty JSON.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json =
            serde_json::to_string_pretty(&self.checkpoint()).map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, json)
    }

    /// Read a checkpoint from disk.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let cp: Checkpoint =
            serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
        Self::restore(&cp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_trajectory() {
        let mut a = Organism::new(21);
        let mut b = Organism::new(21);
        for _ in 0..100 {
            assert_eq!(a.tick(), b.tick());
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = Organism::new(1);
        let mut b = Organism::new(2);
        let ra = a.run(300);
        let rb = b.run(300);
        let la = ra.last().unwrap();
        let lb = rb.last().unwrap();
        assert_ne!((la.x, la.y, la.heading), (lb.x, lb.y, lb.heading));
    }

    #[test]
    fn tick_advances_counters() {
        let mut org = Organism::new(3);
        // Neurons need a few steps to charge before the first spike.
        for _ in 0..100 {
            org.tick();
        }
        assert_eq!(org.stats.ticks, 100);
        assert!(org.stats.spikes > 0, "the circuit must produce spikes");
    }

    #[test]
    fn fly_eventually_finds_food_and_learns() {
        let mut org = Organism::new(9);
        org.run(5_000);
        assert!(org.stats.meals > 0, "no meal in 5000 ticks");
        // Weights moved away from their initial value somewhere.
        assert!(
            org.brain.kc_mbon.iter().any(|w| (*w - 2.0).abs() > 1e-6),
            "plastic weights never changed"
        );
    }

    #[test]
    fn affordance_policy_gets_rewarded() {
        let mut org = Organism::new(9);
        org.run(3_000);
        let rewarded: u32 = Affordance::ALL.iter().map(|a| org.policy.count(*a)).sum();
        assert!(rewarded > 0, "policy never saw a reward");
    }

    #[test]
    fn checkpoint_roundtrip_keeps_learned_state() {
        let mut org = Organism::new(11);
        org.run(300);
        let cp = org.checkpoint();
        let restored = Organism::restore(&cp).expect("restore");
        assert_eq!(restored.tick, org.tick);
        assert_eq!(restored.brain.kc_mbon, org.brain.kc_mbon);
        assert_eq!(restored.body, org.body);
        assert_eq!(
            restored.policy.value(Affordance::MeshCompute),
            org.policy.value(Affordance::MeshCompute)
        );
        // it keeps simulating
        let mut restored = restored;
        let before = restored.tick;
        restored.tick();
        assert_eq!(restored.tick, before + 1);
    }

    #[test]
    fn checkpoint_rejects_bad_version() {
        let org = Organism::new(1);
        let mut cp = org.checkpoint();
        cp.version = 99;
        assert!(Organism::restore(&cp).is_err());
    }

    #[test]
    fn save_and_load_via_disk() {
        let mut org = Organism::new(4);
        org.run(50);
        let path = std::path::Path::new("target").join("test-checkpoint.json");
        org.save(&path).expect("save");
        let loaded = Organism::load(&path).expect("load");
        assert_eq!(loaded.tick, org.tick);
        assert_eq!(loaded.brain.kc_mbon, org.brain.kc_mbon);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn checkpoint_reproduces_the_next_tick_exactly() {
        let mut org = Organism::new(13);
        org.run(400);
        let cp = org.checkpoint();
        let mut restored = Organism::restore(&cp).expect("restore");
        let expected = org.tick();
        let actual = restored.tick();
        assert_eq!(expected, actual);
    }

    #[test]
    fn checkpoint_rejects_mismatched_brain_state() {
        let mut org = Organism::new(2);
        org.run(10);
        let mut cp = org.checkpoint();
        cp.brain.net.states.pop();
        assert!(Organism::restore(&cp).is_err());
    }

    #[test]
    fn meals_change_plastic_weights() {
        let mut org = Organism::new(1);
        // Warm the circuit up so eligibility traces exist, then guarantee a
        // meal by putting a fresh food patch under the fly.
        org.run(200);
        org.world.food[0].x = org.body.x;
        org.world.food[0].y = org.body.y;
        org.world.food[0].amount = 1.0;
        org.run(20);
        assert!(org.stats.meals > 0, "no meal with food under the fly");
        assert!(
            org.brain.kc_mbon.iter().any(|w| (*w - 2.0).abs() > 0.0),
            "no plastic weight changed despite meals"
        );
    }

    #[test]
    fn learning_can_be_switched_off() {
        let mut org = Organism::new(1);
        org.learning_enabled = false;
        org.run(1_000);
        assert!(
            org.brain.kc_mbon.iter().all(|w| (*w - 2.0).abs() < 1e-9),
            "weights moved while learning was disabled"
        );
    }

    #[test]
    fn learned_weights_change_the_trajectory() {
        let mut trained = Organism::new(1);
        let mut frozen = Organism::new(1);
        frozen.learning_enabled = false;
        // Feed both flies identically: a patch kept under the body.
        for _ in 0..120 {
            for org in [&mut trained, &mut frozen] {
                org.world.food[0].x = org.body.x;
                org.world.food[0].y = org.body.y;
                org.world.food[0].amount = 1.0;
                org.tick();
            }
        }
        assert!(trained.stats.meals > 0 && frozen.stats.meals > 0);
        assert!(
            trained
                .brain
                .kc_mbon
                .iter()
                .zip(&frozen.brain.kc_mbon)
                .any(|(a, b)| (a - b).abs() > 1e-6),
            "learning never moved a weight"
        );
        // Same world, same seed, different learned weights: the motor commands
        // must diverge now (FF-12).
        trained.world.food.clear();
        frozen.world.food.clear();
        let mut differs = false;
        for _ in 0..300 {
            let a = trained.tick();
            let b = frozen.tick();
            if a.motor_forward != b.motor_forward || a.motor_turn != b.motor_turn {
                differs = true;
                break;
            }
        }
        assert!(differs, "learned weights never changed the motor command");
    }

    #[test]
    fn chemotaxis_points_at_the_stronger_side() {
        let mut org = Organism::new(3);
        org.world = World::new(1.0, 2);
        org.body.heading = 0.0;
        assert_eq!(org.chemotaxis_turn(), 0.0, "no odour, no bias");
        org.world.food.push(crate::world::Food {
            x: 0.0,
            y: 0.8,
            amount: 1.0,
            odor: 0,
        });
        assert!(
            org.chemotaxis_turn() > 0.0,
            "food on the left must turn left"
        );
        org.world.food[0].y = -0.8;
        assert!(
            org.chemotaxis_turn() < 0.0,
            "food on the right must turn right"
        );
    }

    #[test]
    fn fly_approaches_food_odour() {
        let mut org = Organism::new(3);
        org.world = World::new(1.0, 2);
        org.world.food.push(crate::world::Food {
            x: 0.0,
            y: 0.8,
            amount: 1.0,
            odor: 0,
        });
        let start = org.body.distance_to(0.0, 0.8);
        org.run(300);
        let end = org.body.distance_to(0.0, 0.8);
        assert!(end < start, "start {start:.3} end {end:.3}: no approach");
    }

    #[test]
    fn mesh_split_tick_matches_the_plain_tick() {
        let mut plain = Organism::new(7);
        let mut split = Organism::new(7);
        plain.run(40);
        split.run(40);
        let (external, s) = split.prepare_mesh_tick();
        let dim = crate::circuits::TOTAL;
        let w = split.brain.propagate_matrix();
        let mut currents = crate::linalg::dense_matvec(&w, dim, dim, &s);
        for (c, e) in currents.iter_mut().zip(&external) {
            *c += e;
        }
        let expected = plain.tick();
        let got = split.complete_mesh_tick(currents);
        assert_eq!(expected, got);
    }

    #[test]
    fn train_episode_reports_reward() {
        let mut org = Organism::new(8);
        let ep = org.train_episode(500);
        assert_eq!(ep.ticks, 500);
        assert!(ep.reward >= 0.0);
        // The report shows the rate used during the episode; the policy cools
        // down right after it.
        assert!(ep.epsilon <= 0.15);
        assert!(org.policy.epsilon() < 0.15, "exploration should cool down");
    }
}
