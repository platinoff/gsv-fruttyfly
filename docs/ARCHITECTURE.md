# Architecture - gsv-fruttyfly

## 1. Crate graph

```
fruttyfly-core          (serde only)
   ▲        ▲
   │        │
fruttyfly-hub     fruttyfly-lab ──► fruttyfly-cli  (bin: fruttyfly)
   (ureq,             (axum, tokio)
    base64, sha2)          │
                           ▼
                     fruttyfly-wasm (cdylib, raw ABI)
                           ▲
                     web/app.js (browser)
```

Rules:

- `core` has **no** network, filesystem or clock dependency. It is the same
  code on the hub, in wasm, and in tests.
- `hub` is the only crate that opens a socket for GSV calls.
- `lab` owns the web surface; it never implements simulation logic.
- `cli` is a dispatcher; no simulation logic either.
- `wasm` re-exports `core` through a raw C ABI.

## 2. Core modules

| Module | Responsibility | Key types |
|---|---|---|
| `rng` | deterministic xorshift64* | `Rng` |
| `neuron` | LIF dynamics | `LifParams`, `LifState`, `step()` |
| `connectome` | sparse spiking graph, adjacency list, weight edits, JSON topology import/export | `Connectome`, `ConnectomeConfig`, `NeuronSpec`, `Edge`, `ConnectomeError` |
| `circuits` | the canonical fly circuit, per-population LIF params, k-WTA, motor mapping | `FlyBrain`, `Groups`, `BrainTick`, `population_params()`, `kwta_in_place()` |
| `raster` | bounded rolling spike history | `SpikeRaster` |
| `benchmark` | matched-pairs learning vs frozen control | `LearningBenchmark`, `run_learning_benchmark()` |
| `learning` | three-factor rule, affordance bandit, reward baseline | `ThreeFactorRule`, `CapabilityPolicy`, `Affordance`, `RewardBaseline` |
| `body` | point-mass body in the arena | `Body`, `MotorCommand` |
| `world` | food patches, Gaussian odour plumes, eating | `World`, `Food` |
| `organism` | composition, tick loop, checkpoints | `Organism`, `TickReport`, `EpisodeReport`, `Checkpoint` |
| `stats` | bounded reward window, learning curve | `Stats` |

### 2.1 Neuron model

```
dv/dt = (v_rest - v + I) / tau_m          (Euler, dt = 1 ms)
spike  if v >= v_threshold  →  v = v_reset, refractory = 2 ms
```

### 2.2 Circuit layout (105 neurons)

| Population | Count | Role |
|---|---|---|
| sensory | 16 | antennae, odour drive, feed DANs |
| Kenyon | 64 | sparse olfactory code (k-WTA, k=8) |
| MBON | 8 | valence readout (threshold 0.6, tau 30 ms) |
| DAN | 4 | dopaminergic; driven by \|dopamine\| |
| APL | 1 | global lateral inhibition |
| heading | 8 | compass ring attractor |
| motor | 4 | forward, brake, turn-left, turn-right |

Edges: sparse olfactory receptive fields into KCs (4 receptors each,
weight 1.2), plastic KC→MBON (8 inputs per MBON, initial weight 2.0), KC↔APL,
ring attractor, compass/MBON → motor.

### 2.3 One tick

```
world.odor_at(body) ──► brain.stimulate_odor
body.heading        ──► brain.stimulate_heading
                        brain.step()
                          ├─ external drive (odour, RF→KC, compass, DAN, motor tone)
                          ├─ connectome.propagate(external)   (recurrent + external)
                          ├─ kwta_in_place(KC currents, 8)
                          ├─ connectome.fire(currents)        (LIF, spikes)
                          └─ BrainTick { spikes, kc_active, mbon, mbon_active, motor }
body.step(motor + spontaneous turn noise)
world.eat(body) ──► reward
dopamine = baseline.update(reward)          (RPE)
brain.stimulate_reward(dopamine)
rule.observe(kc_spikes, mbon_spikes)        (eligibility: Hebbian or STDP)
da = compartment_dopamine(dopamine, mbon_spikes)
rule.apply_compartments(da, brain.kc_mbon)  (clamped [0, 4])
brain.sync_plastic()
every 20 ticks: policy.choose(rng)
if reward > 0: policy.reinforce(current_affordance, reward)
stats.push(reward, spikes)
```

Determinism: the only randomness is `Rng`, seeded by `Organism::new(seed)`
and saved in checkpoints. No wall clock, no thread scheduling, no hash-map
iteration order in the numeric path.

## 3. Hub layer (`fruttyfly-hub`)

```
transport.rs   HubTransport trait
               ├─ UreqTransport (real HTTP, optional timeout)
               └─ test Fake
ops.rs         pure bodies: join_body, weights_matvec_body,
               register_tensor_body, chunk_body, f32<->LE bytes,
               chunk_slices, sha256_hex
client.rs      HubClient<T: HubTransport>:
               health, mesh, join, enqueue, poll, upload_chunk,
               register_tensor, dispatch_matvec
               MeshSummary / PeerRow (parsed from the real mesh wire)
```

Failure policy: every method returns `Result<_, String>`; callers decide.
The lab surfaces the error in the mesh panel; the CLI prints it; the organism
never blocks on the hub.

## 4. Lab layer (`fruttyfly-lab`)

```
state.rs   LabState { organism, console ring, last report, hub, seed, token }
           SharedLab = Arc<Mutex<LabState>>
           tick(n) / train(t) / stimulus(r) / set_affordance(a, r) / reset(seed)
           console_since(seq) / subscribe() (broadcast for SSE)
           raster_json(limit) / snapshot()
api.rs     router(lab) -> axum::Router
           GET  /, /app.js, /fruttyfly_wasm.wasm, /health
           GET  /api/lab/{state,console,console/stream,mesh,raster}
           POST /api/lab/{tick,train,stimulus,affordance,auto,reset}
lib.rs     serve(lab, SocketAddr)
```

All handlers answer JSON with `{ok: true|false, ...}`; a poisoned mutex is a
message, never a panic. `MAX_TICKS_PER_CALL = 1000` bounds one request.
`/api/lab/console/stream` is server-sent events (one `console` event per logged
line). When `token` is set (`lab --allow-lan` auto-generates one), every
`/api/*` route requires it as `x-fruttyfly-token` or `?token=`; the page stays
open so the token can be entered.

## 5. CLI (`fruttyfly-cli`)

```
fruttyfly [--hub URL] [--seed N] <command>
  run        [--ticks N] [--verbose] [--train] [--json]
  train      [--episodes N] [--ticks N] [--json]
  mesh       [--json] [--join] [--polls N] [--interval-secs S]  # live hub probe
  lab        [--port 9781] [--allow-lan] [--token T]
  connectome [--json]
  fly        [--json] [--watch] [--interval-secs S] [--count N]
  checkpoint save --out FILE [--ticks N] | load --input FILE [--ticks N]
  bench      [--ticks N] [--json]     # measured us/tick, ticks/s
  learn-bench [--seeds N] [--ticks N] [--json]  # learning vs frozen control
  foraging-bench [--seeds N] [--episodes N] [--ticks N] [--json]
                                      # learn vs frozen vs random walk
  mesh-compute [--shards N] [--warmup-ticks N] [--wait-secs N] [--json]
                                      # KC->MBON slab on the mesh
```

## 6. WASM ABI (`fruttyfly-wasm`)

```
ff_init(seed: u32)
ff_step(steps: u32) -> f32
ff_state_json() -> *const u8   // UTF-8 snapshot, valid until next call
ff_state_len() -> u32
```

No `wasm-bindgen`, no JS toolchain: `web/app.js` can instantiate the module
with `WebAssembly.instantiateStreaming` and read linear memory. Built by
`cargo xtask wasm` into `web/fruttyfly_wasm.wasm` (gitignored).

## 7. Data and persistence

- Checkpoints: JSON, schema `Checkpoint` v2 (see `TZ.md` §6.4) - full
  simulation state (membrane potentials, last spikes, brain dopamine, traces),
  so a restored fly reproduces the next tick exactly.
- Web assets: `web/index.html`, `web/app.js`, embedded at compile time via
  `include_str!`.
- No database, no secrets, no `data/` content committed.

## 8. Failure modes

| Failure | Behaviour |
|---|---|
| Hub down | `mesh` panel shows `ok:false`; organism keeps running; CLI prints the error |
| Port 9781 busy | `lab` exits with a clear serve error |
| Bad checkpoint | `Organism::load` returns a descriptive error (version / weight count) |
| Malformed hub JSON | tolerant parser returns empty/default rows, never panics |
| Request over 1000 ticks | clamped |
| Poisoned lab mutex | `{ok:false,error:"lab state poisoned"}` |

## 9. Extension points

- **New neuron population**: add a field to `Groups`, push specs in
  `FlyBrain::new`, wire edges; `TOTAL` grows automatically.
- **New learning rule**: implement next to `ThreeFactorRule`, keep it
  `observe`/`apply` shaped so the organism can swap it.
- **New GSV op**: add a body builder in `hub::ops`, a typed call in
  `HubClient`, and a row in `RESEARCH.md` §5.
- **New lab panel**: extend `LabState::snapshot()` and the JS renderer; the
  API stays JSON-only.

## 10. Test map

| Suite | Count | Covers |
|---|---|---|
| `fruttyfly-core` | 113 | RNG, LIF (incl. SFA), connectome validation + JSON roundtrip + state snapshot, k-WTA, circuit activity + odour separation + APL/DAN + plastic motor influence, per-population params, raster ring, learning rule (Hebbian/STDP, compartments, shape errors), bandit, body (incl. wall reflex), world, organism determinism, learned-trajectory divergence, exact checkpoints, learning + foraging benchmarks, dense matvec |
| `fruttyfly-hub` | 27 | byte ops, SHA-256 vectors, chunking, request bodies, client calls over a fake transport, mesh parsing + capability rows, sys load, poll loop, group result assembly, error propagation |
| `fruttyfly-lab` | 21 | state ring, tick cap, snapshot shape, reset, stimulus, affordance control, raster, SSE broadcast, token gate, wasm file, auto rate, router endpoints |
| `fruttyfly-wasm` | 5 | ABI before/after init, state buffer, state JSON shape |
| `fruttyfly-cli` | 12 | clap definition, defaults, global flags, bench, learn-bench, foraging-bench, mesh join/polls, mesh-compute, fly watch, train json, checkpoint roundtrip |
| **total** | **178** | |
