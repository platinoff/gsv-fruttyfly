//! Learning in the fly: a three-factor rule for the mushroom body and a
//! small bandit policy over GSV affordances.
//!
//! Three-factor learning is the honest minimal model of associative memory:
//! a Hebbian eligibility trace (pre x post) is written by activity alone, and
//! a global dopamine signal decides whether the trace becomes a weight change.
//! That is exactly the mushroom-body skeleton (Kenyon cell -> MBON synapses,
//! dopaminergic DAN compartments) and it stays local, online, and cheap.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;

/// How the eligibility trace is accumulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EligibilityMode {
    /// Symmetric Hebbian trace: `e += post_trace * pre_trace`.
    HebbianTrace,
    /// Pairwise STDP window: pre-before-post potentiates, post-before-pre
    /// depresses by `ltd_ratio`.
    StdpWindow,
}

/// Online three-factor plasticity over a dense `post x pre` weight matrix.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreeFactorRule {
    /// Learning rate.
    pub eta: f32,
    /// Trace decay per step (`0..1`).
    pub decay: f32,
    /// Weight floor.
    pub w_min: f32,
    /// Weight ceiling.
    pub w_max: f32,
    /// Eligibility variant.
    pub mode: EligibilityMode,
    /// LTD fraction used by [`EligibilityMode::StdpWindow`].
    pub ltd_ratio: f32,
    n_pre: usize,
    n_post: usize,
    pre_trace: Vec<f32>,
    post_trace: Vec<f32>,
    eligibility: Vec<f32>,
}

impl ThreeFactorRule {
    /// Rule for a `n_post x n_pre` weight matrix.
    pub fn new(n_pre: usize, n_post: usize) -> Self {
        Self {
            eta: 0.2,
            decay: 0.95,
            w_min: 0.0,
            w_max: 4.0,
            mode: EligibilityMode::HebbianTrace,
            ltd_ratio: 0.5,
            n_pre,
            n_post,
            pre_trace: vec![0.0; n_pre],
            post_trace: vec![0.0; n_post],
            eligibility: vec![0.0; n_post * n_pre],
        }
    }

    /// Number of weights the rule covers.
    pub fn weight_count(&self) -> usize {
        self.eligibility.len()
    }

    /// Current eligibility of one synapse.
    pub fn eligibility_at(&self, pre: usize, post: usize) -> f32 {
        self.eligibility
            .get(post * self.n_pre + pre)
            .copied()
            .unwrap_or(0.0)
    }

    /// Consume one step of pre/post spikes: decay traces, then accumulate
    /// `post_trace * pre_trace` into each synapse's eligibility.
    pub fn observe(&mut self, pre: &[bool], post: &[bool]) {
        for i in 0..self.n_pre {
            let s = pre.get(i).copied().unwrap_or(false);
            self.pre_trace[i] = self.pre_trace[i] * self.decay + if s { 1.0 } else { 0.0 };
        }
        for j in 0..self.n_post {
            let s = post.get(j).copied().unwrap_or(false);
            self.post_trace[j] = self.post_trace[j] * self.decay + if s { 1.0 } else { 0.0 };
        }
        for j in 0..self.n_post {
            for i in 0..self.n_pre {
                let pair = match self.mode {
                    EligibilityMode::HebbianTrace => self.post_trace[j] * self.pre_trace[i],
                    EligibilityMode::StdpWindow => {
                        let pre_spiked = pre.get(i).copied().unwrap_or(false);
                        let post_spiked = post.get(j).copied().unwrap_or(false);
                        let ltp = if post_spiked { self.pre_trace[i] } else { 0.0 };
                        let ltd = if pre_spiked { self.post_trace[j] } else { 0.0 };
                        ltp - self.ltd_ratio * ltd
                    }
                };
                let e = &mut self.eligibility[j * self.n_pre + i];
                *e = *e * self.decay + pair;
            }
        }
    }

    /// Apply the third factor with one dopamine value for every compartment:
    /// `dw = eta * dopamine * eligibility`.
    ///
    /// Returns how many weights actually changed, or a shape error - a
    /// mismatch must never be a silent no-op.
    pub fn apply(&mut self, dopamine: f32, weights: &mut [f32]) -> Result<usize, String> {
        let da = vec![dopamine; self.n_post];
        self.apply_compartments(&da, weights)
    }

    /// Apply the third factor with one dopamine value per post compartment:
    /// `dw[j,i] = eta * dopamine[j] * eligibility[j,i]`.
    ///
    /// This is the mushroom-body shape: DANs deliver dopamine locally to
    /// MBON compartments, not uniformly over the whole lobe. Shape mismatches
    /// are errors, never a silent zero.
    pub fn apply_compartments(
        &mut self,
        dopamine: &[f32],
        weights: &mut [f32],
    ) -> Result<usize, String> {
        if weights.len() != self.eligibility.len() {
            return Err(format!(
                "plasticity weights: expected {} ({}x{}), got {}",
                self.eligibility.len(),
                self.n_post,
                self.n_pre,
                weights.len()
            ));
        }
        if dopamine.len() != self.n_post {
            return Err(format!(
                "dopamine compartments: expected {}, got {}",
                self.n_post,
                dopamine.len()
            ));
        }
        let mut changed = 0;
        for j in 0..self.n_post {
            let da = dopamine.get(j).copied().unwrap_or(0.0);
            for i in 0..self.n_pre {
                let idx = j * self.n_pre + i;
                let dw = self.eta * da * self.eligibility[idx];
                if dw.abs() <= 1e-9 {
                    continue;
                }
                let old = weights[idx];
                weights[idx] = (weights[idx] + dw).clamp(self.w_min, self.w_max);
                if weights[idx] != old {
                    changed += 1;
                }
            }
        }
        Ok(changed)
    }
}

/// Distribute one reward prediction error over MBON compartments.
///
/// Active compartments receive the full error; inactive ones a quarter of it
/// (tonic DAN floor) so a recently eligible synapse is not starved when its
/// MBON is momentarily silent. With no active MBON the error is broadcast.
pub fn compartment_dopamine(rpe: f32, mbon_spikes: &[bool]) -> Vec<f32> {
    let active = mbon_spikes.iter().filter(|s| **s).count();
    if active == 0 {
        return vec![rpe; mbon_spikes.len()];
    }
    mbon_spikes
        .iter()
        .map(|s| if *s { rpe } else { rpe * 0.25 })
        .collect()
}

/// GSV affordances the fly can decide to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Affordance {
    /// Offload a neural slab to the mesh (`/api/wgpu/task/enqueue`).
    MeshCompute,
    /// Sample the hub's vision feed.
    VisionFeed,
    /// Draw into the web lab panel.
    UiPanel,
    /// Write a line into the console.
    ConsoleLog,
    /// Persist a checkpoint.
    Checkpoint,
}

impl Affordance {
    /// Every affordance, in stable index order.
    pub const ALL: [Affordance; 5] = [
        Affordance::MeshCompute,
        Affordance::VisionFeed,
        Affordance::UiPanel,
        Affordance::ConsoleLog,
        Affordance::Checkpoint,
    ];

    /// Stable index used by the policy vectors.
    pub fn index(self) -> usize {
        match self {
            Affordance::MeshCompute => 0,
            Affordance::VisionFeed => 1,
            Affordance::UiPanel => 2,
            Affordance::ConsoleLog => 3,
            Affordance::Checkpoint => 4,
        }
    }

    /// Short machine name.
    pub fn as_str(self) -> &'static str {
        match self {
            Affordance::MeshCompute => "mesh-compute",
            Affordance::VisionFeed => "vision-feed",
            Affordance::UiPanel => "ui-panel",
            Affordance::ConsoleLog => "console-log",
            Affordance::Checkpoint => "checkpoint",
        }
    }

    /// From a stable index.
    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    /// From the short machine name (`mesh-compute`, `vision-feed`, ...).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == name)
    }
}

/// Epsilon-greedy value policy over [`Affordance`]s.
///
/// Every affordance is surveyed once before exploitation starts, so the fly
/// touches the whole GSV surface at least once; afterwards it exploits the
/// best sample-average reward.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPolicy {
    values: Vec<f32>,
    counts: Vec<u32>,
    tried: Vec<u32>,
    epsilon: f32,
}

impl CapabilityPolicy {
    /// Fresh policy with exploration rate `epsilon`.
    pub fn new(epsilon: f32) -> Self {
        let n = Affordance::ALL.len();
        Self {
            values: vec![0.0; n],
            counts: vec![0; n],
            tried: vec![0; n],
            epsilon: epsilon.clamp(0.0, 1.0),
        }
    }

    /// Exploration rate.
    pub fn epsilon(&self) -> f32 {
        self.epsilon
    }

    /// Learned value of one affordance.
    pub fn value(&self, a: Affordance) -> f32 {
        self.values.get(a.index()).copied().unwrap_or(0.0)
    }

    /// Number of times an affordance was reinforced.
    pub fn count(&self, a: Affordance) -> u32 {
        self.counts.get(a.index()).copied().unwrap_or(0)
    }

    /// Pick an affordance: explore randomly, otherwise survey the first
    /// untried arm, otherwise exploit the best value (ties go to the
    /// least-tried arm).
    pub fn choose(&mut self, rng: &mut Rng) -> Affordance {
        let all: Vec<usize> = (0..Affordance::ALL.len()).collect();
        self.choose_from(rng, &all)
    }

    /// Like [`CapabilityPolicy::choose`] but restricted to `candidates` (e.g.
    /// the patches that can still address a failing test). Falls back to the
    /// full arm set when `candidates` is empty or out of range.
    pub fn choose_from(&mut self, rng: &mut Rng, candidates: &[usize]) -> Affordance {
        let valid: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|i| *i < Affordance::ALL.len())
            .collect();
        if valid.is_empty() {
            let i = self.pick(rng, None);
            return Affordance::from_index(i).unwrap_or(Affordance::MeshCompute);
        }
        let i = self.pick(rng, Some(&valid));
        Affordance::from_index(i).unwrap_or(Affordance::MeshCompute)
    }

    /// Shared ε-greedy pick over an optional candidate subset.
    fn pick(&mut self, rng: &mut Rng, candidates: Option<&[usize]>) -> usize {
        let arm = |k: usize| -> usize {
            match candidates {
                Some(c) => c[k],
                None => k,
            }
        };
        let n = candidates.map_or(Affordance::ALL.len(), <[usize]>::len);
        let i = if rng.next_f32() < self.epsilon {
            arm(rng.range_usize(n))
        } else if let Some(k) = (0..n).position(|k| self.tried[arm(k)] == 0) {
            arm(k)
        } else {
            let mut best = arm(0);
            for k in 1..n {
                let i = arm(k);
                let better = self.values[i] > self.values[best] + 1e-9
                    || ((self.values[i] - self.values[best]).abs() <= 1e-9
                        && self.tried[i] < self.tried[best]);
                if better {
                    best = i;
                }
            }
            best
        };
        if let Some(t) = self.tried.get_mut(i) {
            *t = t.saturating_add(1);
        }
        i
    }

    /// Sample-average update of one arm.
    pub fn reinforce(&mut self, a: Affordance, reward: f32) {
        let i = a.index();
        self.counts[i] = self.counts[i].saturating_add(1);
        let n = self.counts[i] as f32;
        self.values[i] += (reward - self.values[i]) / n;
    }

    /// Softmax probabilities for display in the lab.
    pub fn probs(&self) -> Vec<f32> {
        let max = self
            .values
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = self.values.iter().map(|v| (v - max).exp()).collect();
        let sum: f32 = exps.iter().sum::<f32>().max(1e-9);
        exps.into_iter().map(|e| e / sum).collect()
    }

    /// Cool exploration down after an episode.
    pub fn decay_epsilon(&mut self) {
        self.epsilon = (self.epsilon * 0.995).max(0.02);
    }
}

/// Running reward baseline used to turn reward into a dopamine (RPE) signal.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RewardBaseline {
    pub mean: f32,
    pub alpha: f32,
}

impl RewardBaseline {
    /// Baseline with smoothing `alpha`.
    pub fn new(alpha: f32) -> Self {
        Self {
            mean: 0.0,
            alpha: alpha.clamp(1e-3, 1.0),
        }
    }

    /// Return the prediction error and move the baseline toward `reward`.
    pub fn update(&mut self, reward: f32) -> f32 {
        let err = reward - self.mean;
        self.mean += self.alpha * err;
        err
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_dopamine_strengthens_active_pairs() {
        let mut rule = ThreeFactorRule::new(2, 2);
        let mut w = vec![0.5f32; 4];
        rule.observe(&[true, false], &[true, false]);
        let changed = rule.apply(1.0, &mut w).unwrap();
        assert!(changed >= 1);
        assert!(w[0] > 0.5, "w0={}", w[0]);
        assert_eq!(w[1], 0.5, "inactive post row must not change");
    }

    #[test]
    fn negative_dopamine_weakens() {
        let mut rule = ThreeFactorRule::new(1, 1);
        let mut w = vec![0.5f32];
        rule.observe(&[true], &[true]);
        rule.apply(-1.0, &mut w).unwrap();
        assert!(w[0] < 0.5);
    }

    #[test]
    fn zero_dopamine_changes_nothing() {
        let mut rule = ThreeFactorRule::new(1, 1);
        let mut w = vec![0.5f32];
        rule.observe(&[true], &[true]);
        assert_eq!(rule.apply(0.0, &mut w).unwrap(), 0);
        assert_eq!(w[0], 0.5);
    }

    #[test]
    fn weights_are_bounded() {
        let mut rule = ThreeFactorRule::new(1, 1);
        rule.eta = 10.0;
        let mut w = vec![1.0f32];
        for _ in 0..100 {
            rule.observe(&[true], &[true]);
            rule.apply(1.0, &mut w).unwrap();
        }
        assert!(w[0] <= rule.w_max);
        for _ in 0..100 {
            rule.observe(&[true], &[true]);
            rule.apply(-1.0, &mut w).unwrap();
        }
        assert!(w[0] >= rule.w_min);
    }

    #[test]
    fn eligibility_decays_without_activity() {
        let mut rule = ThreeFactorRule::new(1, 1);
        rule.observe(&[true], &[true]);
        let first = rule.eligibility_at(0, 0);
        assert!(first > 0.0);
        // Traces first decay, then the eligibility itself must fall to zero.
        for _ in 0..200 {
            rule.observe(&[false], &[false]);
        }
        assert!(rule.eligibility_at(0, 0) < first * 1e-3);
    }

    #[test]
    fn wrong_weight_len_is_an_error() {
        let mut rule = ThreeFactorRule::new(2, 2);
        let mut w = vec![0.5f32; 3];
        rule.observe(&[true, true], &[true, true]);
        let err = rule.apply(1.0, &mut w).unwrap_err();
        assert!(err.contains("expected 4"), "{err}");
        assert_eq!(w, vec![0.5f32; 3], "a bad shape must not touch the weights");
    }

    #[test]
    fn wrong_dopamine_len_is_an_error() {
        let mut rule = ThreeFactorRule::new(2, 2);
        let mut w = vec![0.5f32; 4];
        rule.observe(&[true, true], &[true, true]);
        let err = rule.apply_compartments(&[1.0], &mut w).unwrap_err();
        assert!(err.contains("dopamine"), "{err}");
    }

    #[test]
    fn shapes_hold_for_every_population_size() {
        for (pre, post) in [(1usize, 1usize), (64, 8), (8, 64), (0, 3), (3, 0)] {
            let mut rule = ThreeFactorRule::new(pre, post);
            let mut w = vec![1.0f32; pre * post];
            let da = vec![1.0f32; post];
            assert_eq!(rule.apply_compartments(&da, &mut w), Ok(0));
            assert_eq!(rule.weight_count(), pre * post);
        }
    }

    #[test]
    fn affordance_names_roundtrip() {
        for a in Affordance::ALL {
            assert_eq!(Affordance::from_name(a.as_str()), Some(a));
            assert_eq!(Affordance::from_index(a.index()), Some(a));
        }
        assert_eq!(Affordance::from_name("nope"), None);
    }

    #[test]
    fn policy_prefers_rewarding_affordance() {
        let mut p = CapabilityPolicy::new(0.0);
        let mut rng = Rng::new(5);
        for _ in 0..50 {
            let a = p.choose(&mut rng);
            let r = if a == Affordance::MeshCompute {
                1.0
            } else {
                0.0
            };
            p.reinforce(a, r);
        }
        assert_eq!(p.choose(&mut rng), Affordance::MeshCompute);
        assert!(p.value(Affordance::MeshCompute) > 0.9);
    }

    #[test]
    fn policy_surveys_untried_arms_first() {
        let mut p = CapabilityPolicy::new(0.0);
        let mut rng = Rng::new(1);
        let first: Vec<_> = (0..Affordance::ALL.len())
            .map(|_| p.choose(&mut rng))
            .collect();
        for a in Affordance::ALL {
            assert!(first.contains(&a), "missing {a:?} in {first:?}");
        }
    }

    #[test]
    fn choose_from_stays_inside_the_candidate_set() {
        let mut p = CapabilityPolicy::new(0.5);
        let mut rng = Rng::new(7);
        let candidates = [1usize, 3];
        for _ in 0..200 {
            let a = p.choose_from(&mut rng, &candidates);
            assert!(candidates.contains(&a.index()), "picked {a:?}");
        }
    }

    #[test]
    fn choose_from_empty_set_falls_back_to_all_arms() {
        let mut p = CapabilityPolicy::new(0.0);
        let mut rng = Rng::new(3);
        let a = p.choose_from(&mut rng, &[]);
        assert!(Affordance::ALL.contains(&a));
    }

    #[test]
    fn choose_from_exploits_the_best_candidate() {
        let mut p = CapabilityPolicy::new(0.0);
        let mut rng = Rng::new(11);
        p.reinforce(Affordance::UiPanel, 1.0);
        // Mark every candidate tried once so the untried survey cannot interfere.
        for _ in 0..3 {
            p.choose_from(&mut rng, &[0, 2, 4]);
        }
        assert_eq!(p.choose_from(&mut rng, &[0, 2, 4]), Affordance::UiPanel);
    }

    #[test]
    fn policy_probs_are_a_distribution() {
        let p = CapabilityPolicy::new(0.1);
        let probs = p.probs();
        assert_eq!(probs.len(), Affordance::ALL.len());
        let sum: f32 = probs.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5, "sum={sum}");
    }

    #[test]
    fn baseline_converges_to_constant_reward() {
        let mut b = RewardBaseline::new(0.1);
        let mut err = 1.0;
        for _ in 0..200 {
            err = b.update(2.0);
        }
        assert!(err.abs() < 1e-3, "err={err}");
        assert!((b.mean - 2.0).abs() < 1e-2);
    }

    #[test]
    fn stdp_mode_potentiates_pre_before_post() {
        let mut rule = ThreeFactorRule::new(1, 1);
        rule.mode = EligibilityMode::StdpWindow;
        rule.observe(&[true], &[false]);
        rule.observe(&[false], &[true]);
        assert!(rule.eligibility_at(0, 0) > 0.0);
    }

    #[test]
    fn stdp_mode_depresses_post_before_pre() {
        let mut rule = ThreeFactorRule::new(1, 1);
        rule.mode = EligibilityMode::StdpWindow;
        rule.observe(&[false], &[true]);
        rule.observe(&[true], &[false]);
        assert!(rule.eligibility_at(0, 0) < 0.0);
    }

    #[test]
    fn hebbian_mode_is_order_independent() {
        let mut a = ThreeFactorRule::new(1, 1);
        a.observe(&[true], &[false]);
        a.observe(&[false], &[true]);
        let mut b = ThreeFactorRule::new(1, 1);
        b.observe(&[false], &[true]);
        b.observe(&[true], &[false]);
        assert!((a.eligibility_at(0, 0) - b.eligibility_at(0, 0)).abs() < 1e-6);
    }

    #[test]
    fn compartments_gate_the_weight_update() {
        let mut rule = ThreeFactorRule::new(1, 2);
        let mut w = vec![0.5f32, 0.5];
        rule.observe(&[true], &[true, true]);
        let changed = rule.apply_compartments(&[1.0, 0.0], &mut w).unwrap();
        assert_eq!(changed, 1);
        assert!(w[0] > 0.5);
        assert_eq!(w[1], 0.5);
    }

    #[test]
    fn compartment_dopamine_targets_active_mbon() {
        assert_eq!(
            compartment_dopamine(0.4, &[true, false, true, false]),
            vec![0.4, 0.1, 0.4, 0.1]
        );
        assert_eq!(
            compartment_dopamine(0.4, &[false; 4]),
            vec![0.4; 4],
            "silent circuit must fall back to broadcast"
        );
    }

    #[test]
    fn affordance_index_roundtrip() {
        for a in Affordance::ALL {
            assert_eq!(Affordance::from_index(a.index()), Some(a));
        }
        assert_eq!(Affordance::from_index(99), None);
    }
}
