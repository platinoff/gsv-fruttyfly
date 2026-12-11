# Research notes - gsv-fruttyfly

Living document. Every simplification in the code should be traceable to a
line here; every claim about the real fly should be traceable to a source.

Status: 2026-12-09, FF-0. Written from the FlyWire / mushroom-body / e-prop
literature and from the actual GSV mesh surface in `S:/rust/GSV`.

## 1. What the real fly brain is

| Fact | Value | Source |
|---|---|---|
| Neurons in an adult female brain (whole brain, both optic lobes) | **139,255** | FlyWire, Dorkenwald et al., *Nature* 634 (2024) |
| Chemical synapses between those proofread neurons | **54.5 million** | same |
| Synapse points including non-proofread segments | ~130 million | FlyWire data release v783 |
| Hemibrain (earlier partial reconstruction) | ~20,000 uncropped neurons, ~14M synapses | Scheffer et al., cited in the FlyWire paper |
| Larva whole brain (first instar) | 3,016 neurons | Winding et al. 2023, cited in FlyWire |
| Cell types annotated | >8,400 | FlyWire / Schlegel et al., *Nature* 2024 |
| Neuropil regions with synapse counts | 78 | Virtual Fly Brain / FlyWire v783 |

Implication: a consumer PC cannot simulate 139k neurons with realistic
dynamics at interactive speed, and this project does not pretend to. The
project is a **scaled model organism**: a few hundred synapses that exhibit
the same *motifs* (sparse coding, associative plasticity, compass ring,
motor readout) and the same *wiring to the ecosystem*.

## 2. Mushroom body - the learning circuit we model

The mushroom body (MB) is the insect associative-learning centre:

- ~**2000 Kenyon cells (KCs)** per hemisphere, 21 MBON types, 20 DAN types,
  15 compartments (Aso et al., *eLife* 2014, "The neuronal architecture of the
  mushroom body provides a logic for associative learning").
- Odours are encoded as **sparse, high-dimensional KC activity** (pattern
  separation). MBONs read that code; dopaminergic neurons (DANs) deliver a
  reinforcement signal to compartmentalised KC→MBON synapses.
- This is the canonical three-factor circuit: pre activity × post activity ×
  neuromodulator.

The fly also uses the MB for foraging decisions; a published spiking model of
foraging in flying insects shows the same decomposition (sensory coding →
associative valence → motor program): Nawrot lab, *PNAS* 2020, "A spiking
neural program for sensorimotor control during foraging in flying insects".

### What fruttyfly keeps

- 64 KCs, 8 MBONs, 4 DANs, 1 APL inhibitory neuron.
- `k`-WTA sparse code (8/64 = 12.5% active; biology is roughly 5-10%).
- Plastic KC→MBON weights updated by `η · dopamine · eligibility`.
- Dopamine = reward prediction error (reward − running baseline), the
  minimal TD-style teaching signal.

### What fruttyfly simplifies

- 64 KCs instead of ~2000 per hemisphere; no compartmentalised MBON dendrites.
- LIF neurons instead of biophysical conductance models.
- One global dopamine scalar instead of 20 DAN compartments.
- No octopamine/serotonin, no hemibrain connectome.

## 3. Connectome-constrained models

Lappalainen et al., *Nature* 634, 1132-1140 (2024), "Connectome-constrained
networks predict neural activity across the fly visual system": a deep
mechanistic network built from the optic-lobe connectome, with unknown
neuron/synapse parameters optimised for motion detection, predicted activity
across 26 experimental studies. Code: `TuragaLab/flyvis` (MIT).

Lesson used here: **connectivity alone is a strong prior**, but dynamics
parameters are not known - they must be chosen, optimised, or (in our case)
documented. During FF-0 the LIF/MBON parameters had to be tuned empirically
(MBON threshold 0.6, tau 30 ms) because the default LIF was just below
threshold; this is recorded, not hidden.

## 4. Learning rule - e-prop family

Bellec et al., *Nature Communications* 11, 3625 (2020), "A solution to the
learning dilemma for recurrent networks of spiking neurons" introduced
**e-prop**: eligibility traces (local, online) multiplied by a learning
signal, avoiding BPTT. It is the biologically plausible parent of our rule:

```
Δw_ij = -η Σ_t  L_j(t) · e_ij(t)          (e-prop)
Δw_ij =  η · dopamine · eligibility_ij   (fruttyfly, simplified)
```

Differences: no adaptive threshold, no recurrent learning signal, no
surrogate gradient; the dopamine scalar replaces `L_j(t)`. That is enough to
demonstrate associative learning and to keep the rule local and cheap.

Two eligibility variants are implemented (`EligibilityMode`):

- **HebbianTrace** (default): `e += post_trace * pre_trace`, symmetric in time;
- **StdpWindow**: `e += [post spike] * pre_trace - ltd_ratio * [pre spike] * post_trace`,
  the classic pre-before-post LTP / post-before-pre LTD window.

Dopamine is delivered per MBON compartment: active compartments receive the
full RPE, inactive ones a quarter (a documented tonic floor - without it the
teaching signal almost never coincides with an eligible synapse). The
matched-pairs benchmark in §7 measures whether any of this helps behaviour.

## 5. GSV mesh as a compute substrate

From the GSV source (`src/boxes/wgpu.rs`), the hub exposes these peer ops:

| Op | Dims | FLOPs / iter | Use in fruttyfly |
|---|---|---|---|
| `matmul64` | 64×64 | 524,288 | dense 64×64 blocks (AL projection) |
| `matvec` | 256×1024 | 524,288 | generic dense layer |
| `matvec_shard` | 256×1024 | 524,288 | sharded layer |
| `mlpblock` | 1024×1024 | 1,048,576 | two chained matvecs + SiLU |
| `layernorm` | 1024 | 2,048 | normalisation |
| `softmax` | 1024 | 2,048 | policy / attention-like readout |
| `minilm` | 1024×1024 | 524,288 | one mini-LM layer |
| `weights_matvec` | by-tensor | 7,340,032 (upper bound) | **KC→MBON slab** - real trained weights |
| `weights_matvec_block` | by-block | - | multi-tensor block |

Key architectural fact: `weights_matvec` runs against a tensor registered in
the hub's weight store, so the fly's *own* learned weights can be shipped to
the mesh, verified against the hub's CPU reference, and returned. That is the
honest definition of "the fly's wires reach other devices".

Constraints observed in the hub code:
- peer join carries `device_class` (bounded lowercase alnum/dash) and optional
  `cores` / `device_memory`;
- a peer lease expires (`lease_until`), poll refreshes it;
- heavyweight ops (`weights_matvec*`) are routed only to peers with fresh
  proofs (`proof_gate`) - a new peer bootstraps on lighter probe ops first;
- tensors are content-addressed by SHA-256 chunks and must total exactly
  `rows*cols*4` bytes;
- `x` for `weights_matvec` is limited by the 256 KiB POST cap (`x_spec`
  `onehot:<index>:<len>` exists for huge vectors).

Implication for FF-5: a new fly peer must first prove itself on a light op
(e.g. `matmul64`), exactly like the browser peers; the mesh backend needs a
bootstrap phase. **FF-5 measurement (2026-12-09):** the probe is routed to
proven peers, so a freshly joined fly peer stays unproven while faster peers
are alive; the slab lane itself works regardless (numbers in §7).

## 6. Design decisions derived from the research

| Decision | Why |
|---|---|
| Sparse connectome (adjacency list, not dense N×N) | 139k-neuron graphs are sparse; the data structure should not cap the scale |
| k-WTA instead of relying on emergent inhibition | guaranteed sparse code, testable; APL inhibition is still wired |
| LIF + three-factor rule | cheapest biologically motivated online learner; maps to mesh matvec |
| Reward baseline → dopamine | RPE is the standard teaching signal; without it weights only grow |
| Affordance bandit | makes "learns to use GSV capabilities" a measurable policy, not a slogan |
| Hub client behind a transport trait | wire logic testable without a live hub; failure is explicit |
| Core has `serde` only | the same brain must run in wasm, on the hub, and in tests |
| Raw wasm ABI (no wasm-bindgen) | keeps the UI dependency-free and the build `cargo`-only |

## 7. Measured costs

`cargo run -p fruttyfly-cli -- bench --ticks 5000` on this box
(Windows, MSYS2 GNU toolchain, **debug** build, 8 GiB RAM):

| Metric | Value |
|---|---|
| Organism tick | **83.8 us/tick** (2026-12-10) |
| Throughput | **11,933 ticks/s** |
| 5000 ticks | 0.419 s |

The number is dominated by box load, not by the model: runs on 2026-12-09
measured 80-100 us/tick, and the same binary measured 55.4 us/tick on
2026-12-08. Treat it as an order of magnitude, not a benchmark.
A tick is one brain step (105 LIF neurons, ~250 synapses, k-WTA) plus one
body/world step and the three-factor update. Release builds are faster; FF-3
should record both before any performance claim. The point of the number is
the order of magnitude: a full fly-second (100 ticks at 10 ms body steps)
costs ~5-10 ms of CPU in debug, so thousands of flies could run on one hub.

### Learning vs frozen control

`cargo run -p fruttyfly-cli -- learn-bench --seeds 5 --ticks 3000`:

| Arm | Reward | Meals | Weight drift |
|---|---|---|---|
| learning | 2.800 | 56 | 0.2452 |
| frozen control | 2.800 | 56 | 0.0000 |

Verdict: **no clear effect** at this scale (the trained and frozen arms eat the
same 56 meals). Plasticity demonstrably changes the weights (drift 0.2452 vs
0), but the chemotaxis reflex - not learning - is what finds the food now.
No claim beyond these numbers.

### Foraging benchmark (FF-3, 2026-12-09)

`cargo run -p fruttyfly-cli -- foraging-bench --seeds 5 --episodes 10 --ticks 300`
(and the same with `--ticks 1000`): three arms on identical worlds - the
learning fly, the same fly with plasticity frozen, and a brainless random walk
(70% forward, uniform turn). Each arm runs 10 fresh worlds per seed at 1, 3
and 6 food patches; reward is the mean per run over 5 seeds.

| Food | Learn 300 | Frozen 300 | Random 300 | Learn 1000 | Frozen 1000 | Random 1000 |
|---|---|---|---|---|---|---|
| 1 | 0.800 | 0.800 | 0.400 | 6.800 | 6.800 | 2.000 |
| 3 | 2.200 | 2.200 | 2.200 | 10.600 | 10.200 | 5.200 |
| 6 | 3.000 | 3.000 | 4.150 | 14.150 | 13.250 | 9.200 |

Verdicts (5% band): at 300 ticks - **no clear effect** at 1 and 3 patches,
**baseline ahead** at 6; at 1000 ticks - **no clear effect** at 1 and 3,
**learning leads** at 6 (14.150 vs the 13.250 frozen baseline). Over 1000
ticks the trained fly now beats the random walk at every density - the
chemotaxis reflex (FF-18) is what makes that possible.

Reward curve, 300 ticks, episodes 1..10 (frozen is identical to learn in
every entry, so it is not repeated):

| Food | Arm | Curve |
|---|---|---|
| 1 | learn | 0 0 0 0 0 0 0 0 0 0 |
| 1 | random | 0 0 0 .2 .2 0 0 0 0 0 |
| 3 | learn | .4 0 0 0 0 .2 .2 0 .2 .2 |
| 3 | random | .4 0 0 .2 .4 .2 .4 0 .4 .2 |
| 6 | learn | .4 0 0 0 .2 .2 .2 0 .4 .2 |
| 6 | random | .4 .15 .2 .4 .8 .4 .4 0 .6 .6 |

Two facts are reported as-is:

1. **Learning does not beat a random walk** in this world. At the short
   horizon the random walk earns 2-3x more; at the long horizon the fly
   catches up but never leads.
2. **At FF-3 time the learning and frozen arms were identical** in every
   reported field (reward, meals, per-episode curve) across all densities and
   both horizons: plasticity moved the weights (`learn-bench` drift ~0.04
   after the FF-12 tune) but changed no measurable behaviour in 15 000
   simulated ticks. FF-12 rebuilt the MBON -> motor readout and split the
   arms at 6 patches / 300 ticks (update below).

Honest reading: before FF-18 the fly explored more slowly than a random walk
(slow heading drift, pinned at the arena wall), Kenyon cells burst mainly near
food, and whatever the mushroom body changed did not survive the MBON ->
motor bottleneck. Since FF-18 the chemotaxis reflex steers the fly up the
odour gradient, so it out-forages the random walk; the learning delta on top
of that reflex is still small. This is a statement about the model, not about
real flies.

**FF-12 update (2026-12-09):** the MBON -> motor readout was rebuilt
(approach MBONs excite the forward unit, avoid MBONs hit the brake, the brake
pacemaker dropped to 0.4, eta raised to 0.2). The learning and frozen arms
are now different at 6 food patches / 300 ticks (2.000 vs 1.800, still behind
the random walk's 4.150); at 1 and 3 patches they tie at this sample size and
the 1000-tick arms reconverge. Two tests prove learned weights change the
motor command; the foraging advantage remains unproven.

**FF-14 update (2026-12-09):** the fly now bounces off the arena wall instead
of grinding along it (wall reflex in `Body::step`). The random walker profits
most - 1000-tick reward at 6 patches rose 4.000 -> 9.200 - while the fly's
brain-driven walk stays at 4.600: its heading ring keeps steering it back
into the wall. The reflex fixed the observed "sliding along the wall", not
the fly's weak exploration policy.

**FF-18 update (2026-12-10):** a chemotaxis reflex (odour sampled at the
heading vs ±0.6 rad probes, bounded turn bias) makes the fly actually seek
food: learn-bench reward 0.200 -> 2.800 and the 1000-tick foraging reward now
exceeds the random walk at every density. This is a sensory reflex, not
mushroom-body learning - the trained-vs-frozen gap stays small (one row
reaches "learning leads"). No quality claims.

### Mesh compute: KC->MBON slab (FF-5, 2026-12-09)

`cargo run -p fruttyfly-cli -- mesh-compute --shards 2 --warmup-ticks 1000`
against the live hub (`http://127.0.0.1:9999`, peers online):

| Run | Shards | Done | Executing peer | Hub max_err_model | Local-vs-mesh max_err | Mesh wall | Local matvec |
|---|---|---|---|---|---|---|---|
| 1 | 2 | 2/2 | #45 | 0.0 | 0.0 | 12.29 s | 9.26 us |
| 2 | 4 | 4/4 | #45 | 0.0 | 0.0 | 18.66 s | 8.99 us |
| 3 | 2 | 2/2 | #45 | 0.0 | 0.0 | 6.43 s | 7.88 us |
| 4 | 2 | 2/2 | #45 | 0.0 | 0.0 | 9.26 s | 7.70 us |

What this measures: the fly's learned `8x64` KC->MBON slab (2048 B, one
SHA-256 chunk) is uploaded to the hub weight store, registered as
`fruttyfly.kc_mbon`, and dispatched as a sharded `weights_matvec` with the
current KC spike code as `x`. The hub re-computes each shard's row range with
its own Rust reference and records `max_err_model`; we additionally assemble
the returned partials and compare them with a local `W*x`.

Honest reading:

- **Correctness: exact.** Both the hub-verified error and the independent
  local comparison are `0.0` (the documented horizon for a model mismatch is
  `1e-2`). The transport is bit-faithful.
- **Speed: not a win at this size.** The mesh round-trip is seconds against
  ~8 us of local compute - per-task queueing and peer polling dominate. The
  mesh lane is a correctness/offload proof, not a speed proof, below ~1 M
  weights.
- **Routing reality:** every shard ran on peer #45 (pc-wgpu); the phone #39
  was alive and ready but claimed none in these runs. The fly's own peer
  #46 is never routed work while proven peers are alive (the hub prefers
  them), so the bootstrap probe warms the pipeline but does not earn the
  fly a proof. That is hub routing, not a fly bug - a long-lived fly worker
  would have to poll and execute a probe after the sticky route expires.

## 8. Postmortem: how others fix these failure classes (2026-12-09)

Three failure classes surfaced while building FF-0..FF-2. Each entry records
the symptom, the root cause, prior art, and what we adopted. All prior art is
**literature only** - the product itself is pure Rust with no Python or
PyTorch dependency (GSV format rules).

### 8.1 Quiescent spiking layers ("silencing problem")

- **Symptom:** LIF populations barely spiked; an MBON plateaued at 0.98 with a
  threshold of 1.0; APL plateaued at 0.93 with a threshold of 1.0.
- **Cause:** brief synaptic pulses against slow membrane charging, sparse
  convergence, and thresholds just above the stationary input.
- **Prior art:** this is the well-known *silencing problem* of spiking
  networks. Rossbroich, Gygax & Zenke (2022, *Neuromorph. Comput. Eng.* 2
  044016) show that fluctuation-driven initialization and a homeostatic
  firing-rate lower bound rescue quiescent layers. `snntorch` ships
  `enable_homeostasis` (adaptive threshold) as a built-in. E-prop's ALIF
  neuron adds an adaptive threshold for exactly this reason, and
  `eprop-PyTorch` lengthens the leak constant for long dependencies.
- **Adopted:** measured currents/potentials instead of guessing, tuned
  MBON/APL thresholds and time constants, raised KC→MBON convergence 8→12.
- **Follow-up:** a homeostatic threshold term (spike-frequency adaptation)
  would remove the hand tuning - tracked as FF-11. **FF-11 (2026-12-09):**
  implemented as SFA (`adapt_inc` / `adapt_decay` / `adapt_max`) on the MBON
  and APL populations; base thresholds stay documented in
  `population_params`.

### 8.2 Silent shape mismatch (learning no-op)

- **Symptom:** the plasticity rule applied zero updates forever, while tests
  stayed green.
- **Cause:** the rule owns a dense `n_post x n_pre` matrix, the circuit stored
  only sampled edges, and `apply` returned `0` when the lengths differed.
- **Prior art / practice:** fail loud on shapes (Rust `assert_eq!`,
  `ndarray`/`tch` panic on mismatch), newtype dimensions, `Result` instead of
  a silent sentinel, and tests that assert the *effect* rather than a constant.
- **Adopted:** one dense matrix in `FlyBrain` as the single source of truth,
  `sync_plastic` projects it onto existing edges, and
  `meals_change_plastic_weights` asserts real drift.
- **Follow-up:** make `apply_compartments` return `Result` (or assert)
  instead of `0` on a mismatch.

### 8.3 Ties in k-WTA

- **Symptom:** 64/64 Kenyon cells active with `k = 8`.
- **Cause:** discrete drive values create exact ties; a value-threshold WTA
  keeps every tied value.
- **Prior art:** implementations break ties by stable index order or random
  tie-breaking; biological WTA is inhibition-based (APL), not a hard cutoff.
- **Adopted:** exact top-k by index-sorted order, APL inhibition kept, and a
  regression test with 64 identical drives.

### 8.4 Why the benchmark matters

Connectome-constrained models (Lappalainen et al. 2024) *optimise* the unknown
dynamics parameters instead of hand-tuning them. Our honest benchmark
(trained vs frozen control) is the cheap local version of that discipline:
if plasticity does not beat the control, we say so instead of tuning until
it does.

## 9. Open questions

1. Which real connectome subset (if any) should be imported? **Answered in
   FF-9 (2026-12-11):** only the Zenodo connectivity (CC BY 4.0); FlyWire data
   products (CC BY-NC 4.0) are not imported. Schema in §10.
2. Does the three-factor rule with RPE actually improve foraging over a
   random walk in this world? **Answered in FF-3: no** - learning never led
   and the learning/frozen arms were identical. The open part is now *why*
   (MBON -> motor influence, learning rate, sparse KC activity), tracked by
   FF-11 and the motor-influence ticket.
3. Can KC→MBON offload via `weights_matvec` beat local CPU for our sizes?
   The mesh has per-task overhead; likely no below ~1M weights (FF-5 measures
   it honestly).
4. Which affordance reward definition teaches something meaningful rather
   than a bandit artefact? Current scaffold reinforces on meals (FF-3/FF-9).

## 10. FlyWire subset schema (FF-9, 2026-12-11)

**Owner decision:** import only the FlyWire **connectivity** release (Zenodo
record 10676866), licensed **CC BY 4.0**. FlyWire data products (annotations,
cell types, neuropil labels) are CC BY-NC 4.0 and are not imported. No FlyWire
data is stored in this repository - a local file under `data/` (gitignored)
feeds an importer; only the schema and the derived topology are code.

Attribution: FlyWire (Dorkenwald et al., Nature 2024), connectivity CC BY 4.0.

### Schema (`fruttyfly-core::flywire`)

```json
{
  "source": {"dataset": "FlyWire FAFB connectivity (Zenodo 10676866)", "license": "CC BY 4.0", "attribution": "..."},
  "neurons": [{"root_id": 720575940600000001}],
  "connections": [{"pre_root_id": 720575940600000001, "post_root_id": 720575940600000002, "synapses": 2}],
  "dt_ms": 1.0
}
```

- only root ids and synapse counts - no annotation fields (they would carry
  the CC BY-NC license);
- validation: the license must be exactly `CC BY 4.0`, root ids unique, every
  connection endpoint known, synapses > 0;
- conversion: parallel rows between the same pair are summed and each synapse
  gets `weight_per_synapse` edge weight; root ids become `flywire:<root_id>`
  neurons with role `flywire`, so the result is a plain `ConnectomeConfig`
  (checkpointable, wasm-safe, deterministic).

The subset is deliberately a *slice*: the fly still runs its 105 modelled
neurons. A real import is an experiment the owner can run later - it is not a
claim that the fly reproduces the 139 255-neuron connectome.

## 11. Sources

- Dorkenwald et al., "Neuronal wiring diagram of an adult brain", *Nature*
  634 (2024). https://www.nature.com/articles/s41586-024-07558-y
- Schlegel et al., "Whole-brain annotation and multi-connectome cell typing
  of Drosophila", *Nature* (2024).
- Lappalainen et al., "Connectome-constrained networks predict neural
  activity across the fly visual system", *Nature* 634, 1132-1140 (2024).
  https://www.nature.com/articles/s41586-024-07939-3
- Bellec et al., "A solution to the learning dilemma for recurrent networks
  of spiking neurons", *Nature Communications* 11, 3625 (2020).
  https://www.nature.com/articles/s41467-020-17236-y
- Aso et al., "The neuronal architecture of the mushroom body provides a
  logic for associative learning", *eLife* (2014).
  https://elifesciences.org/articles/04577
- Nawrot lab, "A spiking neural program for sensorimotor control during
  foraging in flying insects", *PNAS* (2020).
  https://www.pnas.org/doi/10.1073/pnas.2009821117
- FlyWire data: https://flywire.ai/ · https://codex.flywire.ai/ ·
  Zenodo record 10676866
- GSV hub surface: `S:/rust/GSV/src/boxes/wgpu.rs`,
  `S:/rust/GSV/src/server/mod.rs` (read 2026-12-09)
