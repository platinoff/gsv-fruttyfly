//! The fly brain as a sparse spiking circuit.
//!
//! Populations follow the insect brain motifs we can actually justify at this
//! scale (see `docs/RESEARCH.md`):
//!
//! - **sensory receptors** (antennae) receive odour drive;
//! - **Kenyon cells** of the mushroom body get a sparse `k`-winners-take-all
//!   code (biology: ~5-10% active per odour; here `8/64`);
//! - **MBONs** read the Kenyon cells through plastic synapses, and **DAN**
//!   neurons carry the dopamine signal that gates that plasticity;
//! - a **heading ring** (central-complex-like) is a ring attractor driven by
//!   the body heading;
//! - **motor neurons** turn heading and MBON valence into a motor command.
//!
//! This is a model organism, not a simulation of the real 139k-neuron
//! connectome. `docs/CONCEPT.md` states the boundary explicitly.

use std::f32::consts::TAU;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::body::MotorCommand;
use crate::connectome::{Connectome, Edge, NeuronSpec};
use crate::neuron::LifParams;
use crate::raster::SpikeRaster;
use crate::rng::Rng;

/// Odour receptor neurons.
pub const SENSORY: usize = 16;
/// Mushroom-body Kenyon cells.
pub const KENYON: usize = 64;
/// Mushroom-body output neurons.
pub const MBON: usize = 8;
/// Dopaminergic neurons.
pub const DAN: usize = 4;
/// Inhibitory giant neuron (lateral inhibition of Kenyon cells).
pub const APL: usize = 1;
/// Compass ring cells.
pub const HEADING: usize = 8;
/// Motor neurons.
pub const MOTOR: usize = 4;
/// Kenyon cells kept active per step by the `k`-WTA.
pub const KC_SPARSE: usize = 8;
/// Total neuron count.
pub const TOTAL: usize = SENSORY + KENYON + MBON + DAN + APL + HEADING + MOTOR;

/// Start offset of every population inside the connectome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Groups {
    pub sensory: usize,
    pub kenyon: usize,
    pub mbon: usize,
    pub dan: usize,
    pub apl: usize,
    pub heading: usize,
    pub motor: usize,
}

/// LIF parameters per functional role.
///
/// The default LIF is the baseline; MBONs are more excitable output cells,
/// motor neurons are fast and snappy, and the inhibitory giant is the fastest
/// cell in the circuit. Every deviation from the default is listed here - the
/// circuit has no hidden tuning.
pub fn population_params(role: &str) -> LifParams {
    match role {
        "mbon" => LifParams {
            // Output stage: highly excitable so a sparse KC burst registers.
            v_threshold: 0.3,
            tau_m_ms: 30.0,
            // FF-11: spike-frequency adaptation keeps a persistently driven
            // MBON from locking high - the threshold rises per spike and
            // decays with a ~20-step time constant.
            adapt_inc: 0.05,
            adapt_decay: 0.95,
            adapt_max: 0.4,
            ..LifParams::default()
        },
        "motor" => LifParams {
            tau_m_ms: 10.0,
            v_threshold: 0.9,
            ..LifParams::default()
        },
        "dopaminergic" => LifParams {
            tau_m_ms: 25.0,
            ..LifParams::default()
        },
        "inhibitory-giant" => LifParams {
            tau_m_ms: 10.0,
            // The single giant inhibitory cell must answer any MB burst, so it
            // is the most excitable neuron in the circuit.
            v_threshold: 0.8,
            // FF-11: adaptation replaces the pure fixed threshold - the giant
            // cell self-limits instead of needing a hand-tuned ceiling.
            adapt_inc: 0.05,
            adapt_decay: 0.95,
            adapt_max: 0.4,
            ..LifParams::default()
        },
        "compass" => LifParams {
            tau_m_ms: 15.0,
            ..LifParams::default()
        },
        "sensory-receptor" => LifParams {
            tau_m_ms: 15.0,
            ..LifParams::default()
        },
        _ => LifParams::default(),
    }
}

fn neuron(name: impl Into<String>, role: &'static str) -> NeuronSpec {
    let mut spec = NeuronSpec::new(name, role);
    spec.params = population_params(role);
    spec
}

impl Groups {
    const fn layout() -> Self {
        let sensory = 0;
        let kenyon = sensory + SENSORY;
        let mbon = kenyon + KENYON;
        let dan = mbon + MBON;
        let apl = dan + DAN;
        let heading = apl + APL;
        let motor = heading + HEADING;
        Self {
            sensory,
            kenyon,
            mbon,
            dan,
            apl,
            heading,
            motor,
        }
    }

    /// Range of the Kenyon cells.
    pub fn kenyon_range(&self) -> Range<usize> {
        self.kenyon..self.kenyon + KENYON
    }

    /// Range of the MBONs.
    pub fn mbon_range(&self) -> Range<usize> {
        self.mbon..self.mbon + MBON
    }

    /// Range of the motor neurons.
    pub fn motor_range(&self) -> Range<usize> {
        self.motor..self.motor + MOTOR
    }

    /// `(name, range)` of every population in connectome row order.
    ///
    /// The ranges tile `0..TOTAL`: a mesh forward can slice the propagation
    /// matrix by population without gaps or overlaps.
    pub fn population_ranges(&self) -> [(&'static str, Range<usize>); 7] {
        [
            ("sensory", self.sensory..self.sensory + SENSORY),
            ("kenyon", self.kenyon_range()),
            ("mbon", self.mbon_range()),
            ("dan", self.dan..self.dan + DAN),
            ("apl", self.apl..self.apl + APL),
            ("heading", self.heading..self.heading + HEADING),
            ("motor", self.motor_range()),
        ]
    }
}

/// What one brain step produced, in a shape the organism and the lab can use.
#[derive(Debug, Clone, PartialEq)]
pub struct BrainTick {
    /// Total spikes across all neurons.
    pub spikes: usize,
    /// Active Kenyon cells.
    pub kc_active: usize,
    /// MBON membrane potentials (valence readout).
    pub mbon: Vec<f32>,
    /// MBON spikes in this step.
    pub mbon_active: usize,
    /// Dopamine level applied this step.
    pub dopamine: f32,
    /// Motor command for the body.
    pub motor: MotorCommand,
}

/// Everything that influences the next brain step (exact checkpoints).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainState {
    pub net: crate::connectome::ConnectomeState,
    pub dopamine: f32,
}

/// Spiking brain with plastic mushroom-body synapses.
#[derive(Debug, Clone)]
pub struct FlyBrain {
    /// Underlying spiking graph.
    pub net: Connectome,
    /// Population layout.
    pub groups: Groups,
    /// Plastic `(kc, mbon)` pairs, ordered as `mbon * KENYON + kc`.
    pub plastic: Vec<(usize, usize)>,
    /// Plastic weights aligned with [`FlyBrain::plastic`].
    pub kc_mbon: Vec<f32>,
    /// Dopamine level set by the last reward.
    pub dopamine: f32,
    /// Kenyon spikes of the last step.
    pub kc_spikes: Vec<bool>,
    /// MBON spikes of the last step.
    pub mbon_spikes: Vec<bool>,
    /// Rolling spike history for the lab (bounded ring).
    pub raster: SpikeRaster,
    /// Sparse olfactory receptive field of every Kenyon cell: `(receptor, w)`.
    kc_rf: Vec<Vec<(usize, f32)>>,
    odor_drive: Vec<f32>,
    heading_drive: f32,
    /// Reused per-step input buffer (WASM-PERF-3: no allocation per tick).
    external: Vec<f32>,
}

impl FlyBrain {
    /// Build the canonical fly circuit for `seed`.
    pub fn new(seed: u64) -> Self {
        let groups = Groups::layout();
        let mut rng = Rng::new(seed ^ 0xF1F1_0001);
        let mut neurons = Vec::with_capacity(TOTAL);
        for i in 0..SENSORY {
            neurons.push(neuron(format!("re.{i}"), "sensory-receptor"));
        }
        for i in 0..KENYON {
            neurons.push(neuron(format!("kc.{i}"), "kenyon"));
        }
        for i in 0..MBON {
            neurons.push(neuron(format!("mbon.{i}"), "mbon"));
        }
        for i in 0..DAN {
            neurons.push(neuron(format!("dan.{i}"), "dopaminergic"));
        }
        neurons.push(neuron("apl", "inhibitory-giant"));
        for i in 0..HEADING {
            neurons.push(neuron(format!("h.{i}"), "compass"));
        }
        for i in 0..MOTOR {
            neurons.push(neuron(format!("mn.{i}"), "motor"));
        }

        let mut edges = Vec::new();
        let mut plastic = Vec::new();

        // Antennae -> Kenyon cells. The antennal-lobe projection is modelled
        // as a direct sparse drive (see `step`): 4 receptors per KC at weight
        // 1.2, which is what makes the k-WTA code actually activate.
        let mut kc_rf = Vec::with_capacity(KENYON);
        for _ in 0..KENYON {
            let mut rf = Vec::with_capacity(4);
            for _ in 0..4 {
                rf.push((rng.range_usize(SENSORY), 1.2));
            }
            kc_rf.push(rf);
        }
        // Receptor neurons feed the dopaminergic neurons (odour context).
        for j in 0..DAN {
            for _ in 0..4 {
                let re = rng.range_usize(SENSORY);
                edges.push(Edge {
                    pre: groups.sensory + re,
                    post: groups.dan + j,
                    weight: 0.4,
                });
            }
        }
        // Kenyon cells -> MBONs: sparse but convergent readout, plastic.
        // Real MBONs are convergence points for hundreds of Kenyon cells; 12
        // of our 64 is the smallest number that reliably registers a burst.
        for mbon in 0..MBON {
            for _ in 0..12 {
                let kc = rng.range_usize(KENYON);
                if plastic.contains(&(kc, mbon)) {
                    continue;
                }
                plastic.push((kc, mbon));
                edges.push(Edge {
                    pre: groups.kenyon + kc,
                    post: groups.mbon + mbon,
                    weight: 2.0,
                });
            }
        }
        plastic.sort_by_key(|&(kc, mbon)| (mbon, kc));
        // Kenyon -> APL -> Kenyon: global lateral inhibition.
        for kc in 0..KENYON {
            // APL integrates the whole MB input in one cell, so each KC
            // synapse must be strong enough for a burst of 8 to reach threshold.
            edges.push(Edge {
                pre: groups.kenyon + kc,
                post: groups.apl,
                weight: 0.6,
            });
            edges.push(Edge {
                pre: groups.apl,
                post: groups.kenyon + kc,
                weight: -0.4,
            });
        }
        // Heading ring attractor: excite neighbours, inhibit the opposite side.
        for i in 0..HEADING {
            edges.push(Edge {
                pre: groups.heading + i,
                post: groups.heading + (i + 1) % HEADING,
                weight: 0.6,
            });
            edges.push(Edge {
                pre: groups.heading + i,
                post: groups.heading + (i + HEADING - 1) % HEADING,
                weight: 0.6,
            });
            edges.push(Edge {
                pre: groups.heading + i,
                post: groups.heading + (i + HEADING / 2) % HEADING,
                weight: -0.4,
            });
        }
        // Compass and valence steer the motor neurons.
        for i in 0..HEADING {
            edges.push(Edge {
                pre: groups.heading + i,
                post: groups.motor + i % MOTOR,
                weight: 0.3,
            });
        }
        // Approach MBONs keep the gait going, avoid MBONs hit the brake. The
        // 0..MBON/2 / MBON/2..MBON split is a documented modelling choice: the
        // learned KC->MBON weights must be able to change the motor command.
        for j in 0..MBON {
            let target = if j < MBON / 2 { 0 } else { 1 };
            edges.push(Edge {
                pre: groups.mbon + j,
                post: groups.motor + target,
                weight: 6.0,
            });
        }

        let net = Connectome::new(neurons, edges, 1.0).expect("fly circuit is a valid connectome");
        // Dense `MBON x KENYON` matrix: the learning rule needs every pair, the
        // connectome only carries the sampled plastic edges (`sync_plastic`).
        let kc_mbon = vec![2.0f32; KENYON * MBON];
        let mut brain = Self {
            net,
            groups,
            plastic,
            kc_mbon,
            dopamine: 0.0,
            kc_spikes: vec![false; KENYON],
            mbon_spikes: vec![false; MBON],
            raster: SpikeRaster::new(200),
            kc_rf,
            odor_drive: Vec::new(),
            heading_drive: 0.0,
            external: Vec::new(),
        };
        brain.sync_plastic();
        brain
    }

    /// Copy the dense plastic matrix into the spiking graph (only the edges
    /// the connectome actually carries).
    pub fn sync_plastic(&mut self) {
        for &(kc, mbon) in &self.plastic {
            let w = self.kc_mbon[mbon * KENYON + kc];
            let pre = self.groups.kenyon + kc;
            let post = self.groups.mbon + mbon;
            let _ = self.net.set_edge_weight(pre, post, w);
        }
    }

    /// Present an odour vector to the antennae.
    pub fn stimulate_odor(&mut self, odor: &[f32]) {
        self.odor_drive = odor.to_vec();
    }

    /// Present the body heading (radians) to the compass ring.
    pub fn stimulate_heading(&mut self, heading: f32) {
        self.heading_drive = heading;
    }

    /// Set the dopamine level for this step (reward prediction error).
    pub fn stimulate_reward(&mut self, dopamine: f32) {
        self.dopamine = dopamine.clamp(-1.0, 1.0);
    }

    /// Advance one millisecond of brain time.
    pub fn step(&mut self) -> BrainTick {
        let external = self.external_drive();
        let currents = self.net.propagate(&external);
        self.finish_step(currents)
    }

    /// This tick's external drive (odour, heading, dopamine, pacemaker) into
    /// the reused buffer. Does not touch membrane state: the mesh can take the
    /// drive and the spike vector, compute the propagation on peers, and hand
    /// the complete currents back to [`FlyBrain::finish_step`].
    pub fn external_drive(&mut self) -> Vec<f32> {
        let n = self.net.len();
        if self.external.len() != n {
            self.external.resize(n, 0.0);
        }
        self.external.fill(0.0);
        let external = &mut self.external;

        // Antennae: odour channels drive receptors round-robin.
        let channels = self.odor_drive.len().max(1);
        for i in 0..SENSORY {
            let o = self.odor_drive.get(i % channels).copied().unwrap_or(0.0);
            external[self.groups.sensory + i] = o * 1.5;
        }
        // Antennal-lobe projection: sparse receptor field into every KC.
        for (kc, rf) in self.kc_rf.iter().enumerate() {
            let mut drive = 0.0;
            for &(re, w) in rf {
                drive += self.odor_drive.get(re % channels).copied().unwrap_or(0.0) * w;
            }
            external[self.groups.kenyon + kc] += drive;
        }

        // Compass: split heading drive between the two nearest ring cells.
        let h = self.heading_drive.rem_euclid(TAU);
        let idx = h / TAU * HEADING as f32;
        let a = (idx.floor() as usize) % HEADING;
        let b = (a + 1) % HEADING;
        let frac = idx.fract();
        external[self.groups.heading + a] += 0.8 * (1.0 - frac);
        external[self.groups.heading + b] += 0.8 * frac;

        // DANs are driven by the magnitude of the dopamine signal.
        let dan_drive = self.dopamine.abs() * 2.0;
        for j in 0..DAN {
            external[self.groups.dan + j] += dan_drive;
        }

        // Central pattern drive keeps the fly walking even without sensory
        // input; sensory and valence circuits modulate it. The forward unit is
        // the gait; the brake unit sits below threshold on purpose so only
        // avoid MBONs (or compass input) can stop the fly.
        external[self.groups.motor] += 4.0;
        external[self.groups.motor + 1] += 0.4;

        external.clone()
    }

    /// Finish a step from complete currents (external drive included):
    /// k-WTA on the Kenyon cells, fire, record the raster.
    pub fn finish_step(&mut self, mut currents: Vec<f32>) -> BrainTick {
        assert_eq!(currents.len(), self.net.len(), "current vector shape");
        let kc_range = self.groups.kenyon_range();
        kwta_in_place(&mut currents[kc_range.clone()], KC_SPARSE);
        let spikes = self.net.fire(&currents);
        self.raster.record(&spikes);

        self.kc_spikes = spikes[kc_range].to_vec();
        self.mbon_spikes = spikes[self.groups.mbon_range()].to_vec();
        let mbon = self.net.potentials()[self.groups.mbon_range()].to_vec();
        BrainTick {
            spikes: spikes.iter().filter(|s| **s).count(),
            kc_active: self.kc_spikes.iter().filter(|s| **s).count(),
            mbon,
            mbon_active: self.mbon_spikes.iter().filter(|s| **s).count(),
            dopamine: self.dopamine,
            motor: motor_command(&spikes, self.groups),
        }
    }

    /// Membrane potentials of every neuron (lab diagnostics).
    pub fn potentials(&self) -> Vec<f32> {
        self.net.potentials()
    }

    /// Dense row-major `TOTAL x TOTAL` propagation matrix `W[post, pre]`,
    /// summed from the connectome's weighted edges.
    ///
    /// This is the matrix the mesh forward shards by population: a peer
    /// computes its rows of `W * spikes`, the hub verifies them, and the fly
    /// assembles the full current vector locally.
    pub fn propagate_matrix(&self) -> Vec<f32> {
        let n = self.net.len();
        let mut w = vec![0.0f32; n * n];
        for e in self.net.edges() {
            w[e.post * n + e.pre] += e.weight;
        }
        w
    }

    /// Snapshot of everything that influences the next step.
    pub fn state_snapshot(&self) -> BrainState {
        BrainState {
            net: self.net.state_snapshot(),
            dopamine: self.dopamine,
        }
    }

    /// Restore a snapshot; `false` on a shape mismatch.
    pub fn restore_state(&mut self, state: &BrainState) -> bool {
        self.dopamine = state.dopamine;
        self.net.restore_state(&state.net)
    }
}

/// Keep exactly the `k` largest values (index order breaks ties), zero the
/// rest. Negative currents of the losers are zeroed too, so the inhibitory
/// pool cannot leak through the sparse readout.
///
/// WASM-PERF-3: O(n) selection instead of a full sort. The selection runs on
/// a copy because `values` is indexed by neuron - it must keep its order.
pub fn kwta_in_place(values: &mut [f32], k: usize) {
    if k == 0 {
        values.fill(0.0);
        return;
    }
    if k >= values.len() {
        return;
    }
    let mut probe = values.to_vec();
    probe.select_nth_unstable_by(k, |a, b| {
        b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal)
    });
    // probe[k] is the (k+1)-th largest: keep everything above it plus the
    // lowest-index ties until exactly k survive (the old stable sort did the
    // same tie-breaking).
    let threshold = probe[k];
    let mut ties_left = k - values.iter().filter(|v| **v > threshold).count();
    for v in values.iter_mut() {
        if *v > threshold {
            continue;
        }
        if *v == threshold && ties_left > 0 {
            ties_left -= 1;
            continue;
        }
        *v = 0.0;
    }
}

/// Translate motor-neuron spikes into a body command.
pub fn motor_command(spikes: &[bool], groups: Groups) -> MotorCommand {
    let m = &spikes[groups.motor_range()];
    let forward = if m[0] && !m[1] { 1.0 } else { 0.0 };
    let turn = (m[2] as i32 - m[3] as i32) as f32 * 0.8;
    MotorCommand { forward, turn }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_has_expected_populations() {
        let brain = FlyBrain::new(7);
        assert_eq!(brain.net.len(), TOTAL);
        assert_eq!(brain.groups.kenyon_range().len(), KENYON);
        assert_eq!(brain.groups.mbon_range().len(), MBON);
        assert!(brain.net.edge_count() > TOTAL, "sparse but connected");
    }

    #[test]
    fn plastic_weights_are_wired_into_the_net() {
        let brain = FlyBrain::new(7);
        assert!(!brain.plastic.is_empty());
        assert_eq!(brain.kc_mbon.len(), KENYON * MBON);
        for &(kc, mbon) in &brain.plastic {
            let w = brain
                .net
                .weight(brain.groups.kenyon + kc, brain.groups.mbon + mbon)
                .expect("plastic edge exists");
            assert_eq!(w, brain.kc_mbon[mbon * KENYON + kc]);
        }
    }

    #[test]
    fn odor_recruits_at_most_k_sparse_kenyon_cells() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_odor(&[1.0; SENSORY]);
        let mut active = 0;
        for _ in 0..100 {
            active = brain.step().kc_active;
            if active > 0 {
                break;
            }
        }
        assert!(active > 0, "odour never recruited Kenyon cells");
        assert!(active <= KC_SPARSE, "active={active}");
    }

    #[test]
    fn kwta_keeps_only_top_k() {
        let mut v = vec![0.1, 0.9, 0.4, -1.0, 0.7];
        kwta_in_place(&mut v, 2);
        assert_eq!(v, vec![0.0, 0.9, 0.0, 0.0, 0.7]);
    }

    #[test]
    fn kwta_breaks_ties_by_count() {
        // Identical drives used to defeat a value-threshold k-WTA.
        let mut v = vec![4.8; 64];
        kwta_in_place(&mut v, 8);
        assert_eq!(v.iter().filter(|x| **x > 0.0).count(), 8);
    }

    #[test]
    fn kwta_with_zero_k_silences_everything() {
        let mut v = vec![1.0, 2.0];
        kwta_in_place(&mut v, 0);
        assert_eq!(v, vec![0.0, 0.0]);
    }

    #[test]
    fn heading_drive_activates_compass_cells() {
        let mut brain = FlyBrain::new(5);
        brain.stimulate_heading(0.0);
        let mut total = 0;
        for _ in 0..10 {
            brain.step();
            let pot = brain.potentials();
            total += (0..HEADING)
                .filter(|i| pot[brain.groups.heading + i] > 0.0)
                .count();
        }
        assert!(total > 0, "compass ring never charged");
    }

    #[test]
    fn dopamine_is_stored_and_clamped() {
        let mut brain = FlyBrain::new(5);
        brain.stimulate_reward(3.0);
        assert_eq!(brain.dopamine, 1.0);
        brain.stimulate_reward(-0.4);
        assert_eq!(brain.dopamine, -0.4);
    }

    #[test]
    fn motor_command_maps_spikes() {
        let groups = Groups::layout();
        let mut spikes = vec![false; TOTAL];
        spikes[groups.motor] = true;
        spikes[groups.motor + 2] = true;
        let cmd = motor_command(&spikes, groups);
        assert_eq!(cmd.forward, 1.0);
        assert!(cmd.turn > 0.0);
        spikes[groups.motor + 1] = true;
        assert_eq!(motor_command(&spikes, groups).forward, 0.0);
    }

    #[test]
    fn mbon_reads_kenyon_activity() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_odor(&[1.0, 1.0]);
        let mut kc = 0;
        let mut mbon = 0;
        for _ in 0..500 {
            let t = brain.step();
            kc += t.kc_active;
            mbon += t.mbon_active;
        }
        assert!(kc > 0, "no Kenyon spikes");
        assert!(mbon > 0, "no MBON spikes despite KC activity");
    }

    #[test]
    fn hand_tuned_populations_carry_adaptation() {
        for role in ["mbon", "inhibitory-giant"] {
            let p = population_params(role);
            assert!(p.adapt_inc > 0.0, "{role}: no adaptation");
            assert!(p.adapt_decay < 1.0, "{role}: adaptation never decays");
            assert!(p.adapt_max > p.adapt_inc, "{role}: cap below one spike");
        }
        // Kenyon cells keep the plain LIF: the k-WTA already normalises them.
        assert_eq!(population_params("kenyon").adapt_inc, 0.0);
    }

    #[test]
    fn population_params_are_finite_and_role_specific() {
        let roles = [
            "sensory-receptor",
            "kenyon",
            "mbon",
            "dopaminergic",
            "inhibitory-giant",
            "compass",
            "motor",
        ];
        for role in roles {
            let p = population_params(role);
            assert!(p.tau_m_ms.is_finite() && p.tau_m_ms > 0.0, "{role}");
            assert!(p.v_threshold.is_finite() && p.v_threshold > 0.0, "{role}");
            assert!(p.refractory_ms >= 0.0, "{role}");
            assert!(p.v_reset <= p.v_threshold, "{role}");
        }
        assert_ne!(
            population_params("mbon").v_threshold,
            population_params("motor").v_threshold
        );
        assert_ne!(
            population_params("mbon").tau_m_ms,
            population_params("kenyon").tau_m_ms
        );
    }

    #[test]
    fn every_neuron_gets_its_population_params() {
        let brain = FlyBrain::new(3);
        for spec in brain.net.neurons() {
            assert_eq!(spec.params, population_params(&spec.role), "{}", spec.role);
        }
    }

    #[test]
    fn raster_records_recent_steps() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_odor(&[1.0, 1.0]);
        for _ in 0..12 {
            brain.step();
        }
        assert_eq!(brain.raster.len(), 12);
        assert!(brain.raster.spike_count() > 0);
        assert_eq!(brain.raster.latest().map(|r| r.len()), Some(TOTAL));
    }

    #[test]
    fn different_odours_separate_kenyon_patterns() {
        let mut a = FlyBrain::new(3);
        let mut b = FlyBrain::new(3);
        a.stimulate_odor(&[1.0, 0.0]);
        b.stimulate_odor(&[0.0, 1.0]);
        let mut set_a = Vec::new();
        let mut set_b = Vec::new();
        for _ in 0..200 {
            a.step();
            b.step();
            if a.kc_spikes.iter().any(|s| *s) && b.kc_spikes.iter().any(|s| *s) {
                set_a = a.kc_spikes.clone();
                set_b = b.kc_spikes.clone();
                break;
            }
        }
        assert!(set_a.iter().any(|s| *s), "odour A never recruited KCs");
        assert!(set_b.iter().any(|s| *s), "odour B never recruited KCs");
        assert_ne!(set_a, set_b, "different odours produced the same KC code");
    }

    #[test]
    fn apl_is_inhibitory_and_spikes_with_kenyon_activity() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_odor(&[1.0, 1.0]);
        let mut apl_spikes = 0;
        for _ in 0..300 {
            brain.step();
            apl_spikes += usize::from(brain.net.last_spikes()[brain.groups.apl]);
        }
        assert!(apl_spikes > 0, "APL never spiked");
        assert!(
            brain
                .net
                .edges()
                .iter()
                .any(|e| e.pre == brain.groups.apl && e.weight < 0.0),
            "APL must have inhibitory outgoing synapses"
        );
    }

    #[test]
    fn dopamine_drives_dan_activity() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_reward(1.0);
        let mut dan_spikes = 0;
        for _ in 0..100 {
            brain.step();
            let g = brain.groups;
            dan_spikes += brain.net.last_spikes()[g.dan..g.dan + DAN]
                .iter()
                .filter(|s| **s)
                .count();
        }
        assert!(dan_spikes > 0, "DANs stayed silent under dopamine drive");
    }

    #[test]
    fn brain_state_roundtrip_reproduces_next_tick() {
        let mut a = FlyBrain::new(3);
        a.stimulate_odor(&[1.0, 0.5]);
        for _ in 0..40 {
            a.step();
        }
        let snap = a.state_snapshot();
        let mut b = FlyBrain::new(3);
        assert!(b.restore_state(&snap));
        a.stimulate_odor(&[0.3, 0.7]);
        b.stimulate_odor(&[0.3, 0.7]);
        assert_eq!(a.step(), b.step());
    }

    #[test]
    fn restore_brain_state_rejects_wrong_shape() {
        let brain = FlyBrain::new(3);
        let mut snap = brain.state_snapshot();
        snap.net.states.pop();
        let mut other = FlyBrain::new(3);
        assert!(!other.restore_state(&snap));
    }

    #[test]
    fn plastic_weights_change_motor_output() {
        let mut low = FlyBrain::new(3);
        let mut high = FlyBrain::new(3);
        low.kc_mbon.fill(0.0);
        high.kc_mbon.fill(4.0);
        low.sync_plastic();
        high.sync_plastic();
        let mut moved = false;
        for _ in 0..300 {
            low.stimulate_odor(&[1.0, 0.5]);
            high.stimulate_odor(&[1.0, 0.5]);
            low.stimulate_heading(0.3);
            high.stimulate_heading(0.3);
            low.stimulate_reward(0.5);
            high.stimulate_reward(0.5);
            let a = low.step().motor;
            let b = high.step().motor;
            if a != b {
                moved = true;
                break;
            }
        }
        assert!(moved, "KC->MBON weights never changed the motor command");
    }

    #[test]
    fn same_seed_same_circuit() {
        let a = FlyBrain::new(42);
        let b = FlyBrain::new(42);
        assert_eq!(a.plastic, b.plastic);
        assert_eq!(a.net.edge_count(), b.net.edge_count());
        let c = FlyBrain::new(43);
        assert_ne!(a.plastic, c.plastic);
    }

    #[test]
    fn population_ranges_tile_the_connectome() {
        let groups = Groups::layout();
        let ranges = groups.population_ranges();
        assert_eq!(ranges.len(), 7);
        let mut at = 0;
        for (_, range) in ranges {
            assert_eq!(range.start, at, "gap or overlap before {range:?}");
            at = range.end;
        }
        assert_eq!(at, TOTAL, "the populations must cover every neuron");
    }

    #[test]
    fn dense_propagate_matrix_matches_the_sparse_graph() {
        let mut brain = FlyBrain::new(3);
        brain.stimulate_odor(&[1.0, 0.5]);
        for _ in 0..60 {
            brain.step();
        }
        let w = brain.propagate_matrix();
        assert_eq!(w.len(), TOTAL * TOTAL);
        let spikes: Vec<f32> = brain
            .net
            .last_spikes()
            .iter()
            .map(|s| if *s { 1.0 } else { 0.0 })
            .collect();
        let dense = crate::linalg::dense_matvec(&w, TOTAL, TOTAL, &spikes);
        let graph = brain.net.propagate(&vec![0.0; TOTAL]);
        let err = crate::linalg::max_abs_diff(&dense, &graph);
        assert!(err < 1e-5, "dense vs graph max_err {err}");
    }

    #[test]
    fn step_splits_into_drive_propagate_and_finish() {
        let mut plain = FlyBrain::new(3);
        let mut split = FlyBrain::new(3);
        plain.stimulate_odor(&[1.0, 0.5]);
        split.stimulate_odor(&[1.0, 0.5]);
        for _ in 0..10 {
            plain.step();
            split.step();
        }
        let external = split.external_drive();
        let currents = split.net.propagate(&external);
        let from_split = split.finish_step(currents);
        assert_eq!(plain.step(), from_split);
    }
}
