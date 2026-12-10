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
            eta: 0.01,
            decay: 0.95,
            w_min: 0.0,
            w_max: 4.0,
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
                let e = &mut self.eligibility[j * self.n_pre + i];
                *e = *e * self.decay + self.post_trace[j] * self.pre_trace[i];
            }
        }
    }

    /// Apply the third factor: `dw = eta * dopamine * eligibility`.
    ///
    /// Returns how many weights actually changed.
    pub fn apply(&mut self, dopamine: f32, weights: &mut [f32]) -> usize {
        if weights.len() != self.eligibility.len() {
            return 0;
        }
        let mut changed = 0;
        for (w, e) in weights.iter_mut().zip(self.eligibility.iter()) {
            let dw = self.eta * dopamine * e;
            if dw.abs() <= 1e-9 {
                continue;
            }
            let old = *w;
            *w = (*w + dw).clamp(self.w_min, self.w_max);
            if *w != old {
                changed += 1;
            }
        }
        changed
    }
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
        let i = if rng.next_f32() < self.epsilon {
            rng.range_usize(Affordance::ALL.len())
        } else if let Some(i) = self.tried.iter().position(|t| *t == 0) {
            i
        } else {
            let mut best = 0usize;
            for i in 1..self.values.len() {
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
        Affordance::from_index(i).unwrap_or(Affordance::MeshCompute)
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
        let changed = rule.apply(1.0, &mut w);
        assert!(changed >= 1);
        assert!(w[0] > 0.5, "w0={}", w[0]);
        assert_eq!(w[1], 0.5, "inactive post row must not change");
    }

    #[test]
    fn negative_dopamine_weakens() {
        let mut rule = ThreeFactorRule::new(1, 1);
        let mut w = vec![0.5f32];
        rule.observe(&[true], &[true]);
        rule.apply(-1.0, &mut w);
        assert!(w[0] < 0.5);
    }

    #[test]
    fn zero_dopamine_changes_nothing() {
        let mut rule = ThreeFactorRule::new(1, 1);
        let mut w = vec![0.5f32];
        rule.observe(&[true], &[true]);
        assert_eq!(rule.apply(0.0, &mut w), 0);
        assert_eq!(w[0], 0.5);
    }

    #[test]
    fn weights_are_bounded() {
        let mut rule = ThreeFactorRule::new(1, 1);
        rule.eta = 10.0;
        let mut w = vec![1.0f32];
        for _ in 0..100 {
            rule.observe(&[true], &[true]);
            rule.apply(1.0, &mut w);
        }
        assert!(w[0] <= rule.w_max);
        for _ in 0..100 {
            rule.observe(&[true], &[true]);
            rule.apply(-1.0, &mut w);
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
    fn wrong_weight_len_is_ignored() {
        let mut rule = ThreeFactorRule::new(2, 2);
        let mut w = vec![0.5f32; 3];
        rule.observe(&[true, true], &[true, true]);
        assert_eq!(rule.apply(1.0, &mut w), 0);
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
    fn affordance_index_roundtrip() {
        for a in Affordance::ALL {
            assert_eq!(Affordance::from_index(a.index()), Some(a));
        }
        assert_eq!(Affordance::from_index(99), None);
    }
}
