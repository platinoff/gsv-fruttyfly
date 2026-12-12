# Plan - gsv-fruttyfly bands

Tickets live on the GSV hub board with `product=gsv-fruttyfly`. This file is
the local mirror of the band plan; the board is the queue.

Legend: ✅ done · 🔄 in progress · ⬜ open · 🔒 owner-gated

| Band | Ticket | Scope | Depends on |
|---|---|---|---|
| **FF-0** | FF-0 | ✅ Register product, workspace scaffold (6 crates), core organism, hub client, lab, CLI, wasm ABI, xtask, docs, gates | - |
| **FF-1** | FF-1 | ✅ Brain core hardening: connectome JSON import/export, per-population LIF params, spike-raster ring, `fruttyfly bench`, circuit tests (APL, DAN, odour separation) | FF-0 |
| **FF-2** | FF-2 | ✅ Learning quality: eligibility variants (Hebbian/STDP), MBON dopamine compartments, matched-pairs benchmark, full-state checkpoint v2 | FF-1 |
| **FF-3** | FF-3 | Foraging benchmark: fixed seeds, food-count variants, reward curve report, honest "does it learn?" verdict | FF-2 |
| **FF-4** | FF-4 | Hub live wires: join as `fruttyfly-sim`, mesh snapshot, lease refresh, poll loop; CLI `mesh --join`; live fail-open proof | FF-0 |
| **FF-5** | FF-5 | Mesh compute backend: chunk upload → register tensor → `weights_matvec` KC→MBON → max_err vs local; bootstrap probe op; local-vs-mesh benchmark | FF-4 |
| **FF-6** | FF-6 | Web lab v2: SSE console, spike raster, live mesh panel, affordance controls, LAN token option | FF-0 |
| **FF-7** | FF-7 | WASM brain in the page: instantiate `fruttyfly_wasm.wasm`, client-side stepping, ABI tests, no wasm-bindgen | FF-6 |
| **FF-8** | FF-8 | CLI polish: `checkpoint save/load`, `fly --watch`, consistent `--json`, exit codes, shell examples | FF-1 |
| **FF-9** | FF-9 | ✅ Connectome import: FlyWire subset schema + license decision (owner: Zenodo connectivity CC BY 4.0 only) | owner |
| **FF-10** | FF-10 | ✅ Remote + CI: `github.com/platinoff/gsv-fruttyfly` (private), push, CI workflow (`RUSTUP_TOOLCHAIN: stable`, ubuntu+windows) | owner |

## FF-0 evidence (done 2026-12-09)

- workspace: `fruttyfly-core`, `-hub`, `-lab`, `-cli`, `-wasm`, `-xtask`
- `cargo test --workspace`: **101 passed / 0 failed**
- `cargo clippy --all-targets -- -D warnings`: clean
- `cargo fmt --all -- --check`: clean
- `cargo xtask wasm`: 193 407 B artifact (194 663 B after FF-1)
- web lab live on `127.0.0.1:9781` (health/state/page 200, then stopped)
- registered in `S:/rust/GSV/docs/gsv/PRODUCTS.md` and `gsv.code-workspace`
  (GSV commit `7f5f89c`); kit wiring `ok`
- docs: README, CONCEPT, TZ, RESEARCH, ARCHITECTURE, PLAN, HANDOFF, NEXT
- repo commits: `d0983c3` (scaffold) + `139a606` (kit wiring); board ticket
  FF-0 `t-1796862185784492100` closed `done` with this evidence

## FF-1 evidence (done 2026-12-09)

- `ConnectomeConfig` JSON roundtrip + validation
  (`json_roundtrip_keeps_topology`, `json_input_is_validated_like_new`,
  `json_defaults_dt_when_missing`)
- per-population LIF params (`population_params`,
  `every_neuron_gets_its_population_params`)
- `SpikeRaster` ring in core, recorded by `FlyBrain`
  (`raster_records_recent_steps`, `ring_stays_bounded`)
- extra circuit proofs: odour pattern separation, APL inhibition, DAN drive
  (`different_odours_separate_kenyon_patterns`,
  `apl_is_inhibitory_and_spikes_with_kenyon_activity`,
  `dopamine_drives_dan_activity`)
- `fruttyfly bench`: **55.4 us/tick, 18,054 ticks/s** (debug) - recorded in
  `RESEARCH.md` §7
- `cargo test --workspace`: **117 passed / 0 failed**; clippy `-D warnings`
  clean
- board ticket FF-1 `t-1796862185903831200` closed `done`

## FF-2 evidence (done 2026-12-09)

- eligibility variants `EligibilityMode::{HebbianTrace, StdpWindow}` with
  order-sensitivity tests
- dopamine compartments: `compartment_dopamine` + `apply_compartments`
  (active MBON full RPE, inactive quarter, broadcast when silent)
- **real learning bug fixed**: the rule's dense `8x64` matrix was length-checked
  against ~90 sparse plastic edges, so `apply` silently changed nothing;
  now a dense matrix with `sync_plastic`, guarded by `meals_change_plastic_weights`
- full-state checkpoint v2 (`ConnectomeState`, `BrainState`) with an exact
  next-tick reproduction test
- `fruttyfly learn-bench`: honest verdict **"no clear effect"** on 5x3000
  (trained reward 0.200 vs control 0.200, drift 0.0032 vs 0)
- `cargo test --workspace`: **135 passed / 0 failed**; clippy clean
- board ticket FF-2 `t-1796862185985343600` closed `done`

## FF-3 evidence (done 2026-12-09)

- three-arm foraging benchmark (`foraging-bench`): learning fly, frozen
  control, brainless random walk; 10 fresh worlds per seed at 1/3/6 food with
  a per-episode reward curve
- honest verdict: **learning never leads** - "baseline ahead" at 300 ticks
  for every density, "no clear effect" at 1000 ticks for 3/6 patches
- the learning and frozen arms are identical in every reported field:
  plasticity moves the weights but not the behaviour at this scale
- numbers and curves in `docs/RESEARCH.md` §7
- `cargo test --workspace`: **140 passed / 0 failed**; clippy clean
- board ticket FF-3 `t-1796862186065673700` closed `done`

## FF-4 evidence (done 2026-12-09)

- CLI `mesh` grew `--join`, `--polls N`, `--interval-secs S`: joins as
  `device_class=fruttyfly-sim`, snapshots the mesh, then polls (each poll
  refreshes the 60 s peer lease)
- live proof against `http://127.0.0.1:9999`: joined as peer **#46**
  (`fruttyfly-sim`, alive), the snapshot saw #39/#45 alive+ready, 2 polls idle
- fail-open: `PollStats` / `poll_round` count transport errors instead of
  dying (unit-tested); a dead hub gives a clean CLI error and the fly still
  runs locally (`run --ticks 100` -> 140 spikes)
- `cargo test --workspace`: **143 passed / 0 failed**; clippy clean
- board ticket FF-4 `t-1796862186145934100` closed `done`

## FF-5 evidence (done 2026-12-09)

- `mesh-compute`: fly warm-up -> KC code + learned `8x64` KC->MBON slab ->
  chunk upload -> register tensor `fruttyfly.kc_mbon` -> bootstrap probe ->
  sharded `weights_matvec` -> group result read-back -> local `W*x` compare
- live runs on 127.0.0.1:9999 (2 and 4 shards): every shard done, hub
  `max_err_model` 0.0, independent local-vs-mesh max_err 0.0 (horizon 1e-2)
- honest limits: mesh wall 6.4-18.7 s vs ~8 us local (no speed win at this
  size); all shards ran on peer #45, and the newly joined fly peer #46 stays
  unproven because the hub routes to proven peers first
- numbers in `docs/RESEARCH.md` §7
- `cargo test --workspace`: **150 passed / 0 failed**; clippy clean
- board ticket FF-5 `t-1796862186225856800` closed `done`

## FF-6 evidence (done 2026-12-09)

- SSE console: `GET /api/lab/console/stream` streams every logged line as a
  `console` event (broadcast ring in `LabState`); the page uses `EventSource`
  and falls back to `?since=` polling while the stream is down
- spike raster: `GET /api/lab/raster?limit=N` returns per-step active neuron
  indices plus the 7 population ranges; the canvas draws them colour-coded
- affordance controls: `POST /api/lab/affordance` forces the current
  affordance and optionally reinforces the arm; clicking an arm in the page
  does the same
- optional LAN token: `lab --allow-lan` auto-generates a session token (or
  `--token`), enforced by middleware on every `/api/*` route via
  `x-fruttyfly-token` or `?token=`; the page itself stays open
- live on :9781: page/health/state 200, SSE delivered tick + afford events,
  raster rows drawn; token probe 401 / 200 / 200 on :9782
- `cargo test --workspace`: **158 passed / 0 failed**; clippy clean
- board ticket FF-6 `t-1796862186307051600` closed `done`

## FF-7 evidence (done 2026-12-09)

- the lab serves the built wasm brain (`GET /fruttyfly_wasm.wasm`,
  `application/wasm`) from `web/fruttyfly_wasm.wasm`; a missing artifact is a
  clear 404 and the page keeps working with the server brain (fail-open)
- the page instantiates it (`WebAssembly.instantiateStreaming`, raw ABI, no
  wasm-bindgen), steps client-side and reads state back through
  `ff_state_json`/`ff_state_len`
- server sync: "Sync to server" re-inits with the server seed and fast-forwards
  to the server tick (same seed + same tick count = same deterministic state);
  "Verify +50" steps the wasm and the server 50 ticks and compares tick/pos
- ABI test: state JSON carries the policy arms, affordance and weight mean
- live: served wasm bytes == `web/fruttyfly_wasm.wasm` (sha256 match,
  197362 B, `application/wasm`); page 200
- `cargo test --workspace`: **160 passed / 0 failed**; clippy clean
- board ticket FF-7 `t-1796862186388736100` closed `done`

## FF-8 evidence (done 2026-12-09)

- `train --json`, `fly --watch [--interval-secs] [--count]` (one organism,
  20 ticks per snapshot) and `checkpoint save|load` on the full-state v2
  checkpoint
- exit codes verified: 0 on success, 1 on a failed command (clap usage
  errors stay 2)
- smoke output: train 2x100 as JSON, 2 watch snapshots, checkpoint saved at
  tick 50 then loaded and advanced to 60
- `cargo test --workspace`: **163 passed / 0 failed**; clippy clean
- board ticket FF-8 `t-1796862186497497600` closed `done`

## FF-11 evidence (done 2026-12-09)

- spike-frequency adaptation in the LIF neuron: `adapt_inc` / `adapt_decay`
  / `adapt_max` params plus `LifState.adapt`, serde-defaulted so old
  connectome/checkpoint JSON keeps its behaviour; enabled on MBON and APL and
  documented in `population_params`
- `apply` / `apply_compartments` now return `Result<usize, String>`: a
  weight, eligibility or dopamine shape mismatch is an explicit error, never
  a silent 0; the organism's by-construction shapes use `expect`
- shape property tests: 1x1, 64x8, 8x64, 0x3, 3x0; bad weights and bad
  dopamine rejected; old JSON without the adaptation fields parses
- measured: adaptation bounds tonic firing in the neuron test; learn-bench
  drift 0.0032 -> 0.0028 with the same reward (still "no clear effect")
- `cargo test --workspace`: **169 passed / 0 failed**; clippy clean
- board ticket FF-11 `t-1796866765545345900` closed `done`

## FF-12 evidence (done 2026-12-09)

- root cause: the MBON->motor readout was behaviourally dead - the brake unit
  was driven far above threshold and every MBON targeted an arbitrary motor
  cell, so learned weights never changed a motor command
- readout rebuilt: approach MBONs (0..4) excite the forward unit, avoid MBONs
  (4..8) hit the brake (weight 6.0); the brake pacemaker dropped 3.0 -> 0.4 so
  only MBONs or compass input can stop the fly; learning rate eta 0.01 -> 0.2
- two tests: `plastic_weights_change_motor_output` (circuit) and
  `learned_weights_change_the_trajectory` (organism, after meals)
- foraging 300 ticks: 6 patches no longer identical - learn 2.000 vs frozen
  1.800 (still behind the random walk's 3.950); 1/3 patches tie at this sample
  size and the 1000-tick arms reconverge
- honest limit: the effect is small - MBON output is only weakly graded by the
  learned weights, so this proves the pathway, not a foraging advantage
- `cargo test --workspace`: **171 passed / 0 failed**; clippy clean
- board ticket FF-12 `t-1796868626762722700` closed `done`

## FF-13 evidence (done 2026-12-09)

- owner feedback: the fly was hard to see, the buttons did not explain
  themselves, clicking did not feel like a result
- server-side **auto life**: `POST /api/lab/auto` sets 0..200 ticks/s and a
  ticker spawned in `serve()` advances the organism on its own (the snapshot
  exposes the rate); the page button toggles it
- **visible fly**: bigger body with wings, heading line and a glow
- **feedback**: every button has a tooltip and writes what it did into an
  action line; the wasm verify pauses auto and refuses to compare a wasm brain
  with a server brain at a different tick (sync is exact: delta tick 0,
  pos 0.00e+0)
- live probe on :9781: auto advanced the organism, sync exact, verify guard,
  sugar/tick feedback, **0 console errors**
- `cargo test --workspace`: **173 passed / 0 failed**; clippy clean
- board ticket FF-13 `t-1796874387935912800` closed `done`

## FF-14 evidence (done 2026-12-09)

- owner observation: with Auto life on, the fly grinds along the arena wall
- wall reflex in `Body::step`: a clamped step mirrors the heading off the
  touched wall (a corner flips both components), so the fly turns back inside
- tests: `wall_reflex_turns_the_fly_away`, `wall_reflex_handles_corners`
- measured: the random walker profits most (1000-tick 6-patch reward
  4.000 -> 9.200) while the brain-driven fly stays at 4.600 - the reflex fixes
  the grinding, not the weak exploration policy (honest note in RESEARCH §7)
- `cargo test --workspace`: **175 passed / 0 failed**; clippy clean
- board ticket FF-14 `t-1796874743113345300` closed `done`

## FF-15 evidence (done 2026-12-10)

- owner ask: a speed slider plus cluster load, to start
- speed slider (0..200 ticks/s) bound to `POST /api/lab/auto`; the label and
  the Auto button follow the server rate
- cluster-load panel: hub CPU / RAM / disk bars and per-peer mesh load
  (mflops, claimed/limit, quota) from the new hub-client parsers for
  `GET /api/sys/metrics` (`SysLoad`) and the mesh `capability` rows
  (`CapabilityRow`), fail-open when the hub is down
- live on :9781: slider 80 -> server rate 80, load panel shows real numbers
  (cpu 23%, ram 80% 5.9/7.4 GiB, disk 85%, 3 peers), 0 console errors
- `cargo test --workspace`: **178 passed / 0 failed**; clippy clean
- board ticket FF-15 `t-1796875274856234200` closed `done`

## FF-16 evidence (done 2026-12-10)

- owner: add fps; the picture tracks weakly with latency
- the KPI strip shows the real redraw rate (drawArena calls per second)
- adaptive state polling: 50 ms at >=50 ticks/s, 100 ms while auto is on,
  1000 ms when off - the arena follows the fly instead of jumping once a second
- live (tab focused): rate 120/s -> fps 17-20 and 120 ticks in 1 s; a
  background tab throttles to ~2 fps (browser timer throttle, not the app)
- `cargo test --workspace`: **178 passed / 0 failed**; clippy clean
- board ticket FF-16 `t-1796876208631611800` closed `done`

## FF-17 evidence (done 2026-12-10)

- owner: fps feels worse and the page stutters; look at how `/sys` updates
- `/sys` itself polls `/api/sys/metrics?sample_ms=500` every 500 ms and
  redraws its history every 60 s - our lab at 50-100 ms is already faster, so
  the stutter was full-DOM churn per frame, not the poll rate
- fast/slow split: the arena and curve draw on every poll, the policy panel
  (with its click handlers) and heavy text rebuild at most once per second
- live after a hard reload with the tab focused: fps 10-16 at 120 ticks/s,
  exactly 120 ticks in one second, policy still updates, 0 console errors
- `cargo test --workspace`: **178 passed / 0 failed**; clippy clean
- board ticket FF-17 `t-1796876643200996400` closed `done`

## FE-2 evidence (done 2026-12-10)

- terminal brick: `POST /api/lab/terminal` runs one fixed allowlisted command
  (`cargo-check-core`, `cargo-version`, `rustc-version`) in the product tree,
  logs the output tail into the console and reinforces the `console-log`
  affordance with the outcome; there is no arbitrary shell and the page never
  sends a program or arguments
- live: `cargo-check-core` ok in ~3.8 s (cargo 1.100.1), the page button shows
  `sandbox ok - cargo-check-core`, 0 console errors
- `cargo test --workspace`: **181 passed / 0 failed**; clippy clean
- board ticket FE-2 `t-1796877074623802500` closed `done`

## FE-1 evidence (done 2026-12-10)

- worker loop: `mesh --join --work N` polls the hub, executes a claimed probe
  task locally and posts the result back (`POST /api/wgpu/task/result`)
- probe executor (`fruttyfly-hub::probe`): `matmul64` with the same matrices
  as the browser page, f32 accumulation against an f64 reference for an
  honest max_err, plus the timing/mflops envelope; unknown or heavyweight ops
  are refused instead of posting a bogus `ok`
- live on 127.0.0.1:9999: joined as peer #46, 2 work rounds, both idle - the
  hub routes to proven peers first, which is the documented routing reality
- `cargo test --workspace`: **186 passed / 0 failed**; clippy clean
- board ticket FE-1 `t-1796877074538834200` closed `done`

## FE-3 evidence (done 2026-12-10)

- coding loop: `POST /api/lab/coding {rounds}` - the fly's five-arm
  affordance policy picks a symbolic patch for a one-function Rust crate
  written under `target/fly-sandbox` (own workspace), the real `cargo test`
  runs and the outcome pays the arm (+1 pass / -0.5 fail)
- live, 6 rounds: mesh-compute pass, the other four arms fail, then
  mesh-compute again - best arm mesh-compute v 1.00, i.e. the bandit learned
  which patch passes the tests
- honest scope: the brain is a five-arm policy, not a code generator; it
  learned the arm, not how to invent the patch
- `cargo test --workspace`: **188 passed / 0 failed**; clippy clean
- board ticket FE-3 `t-1796877074718733800` closed `done`

## FF-33 evidence (done 2026-12-12)

- **історія coding-раундів у лабі:** панель `Coding history` - рядок на епізод
  (rounds, tests, reward) і на раунд (arm, нагорода, тести, рядки diff), у стані
  сторінки (останні 200 рядків), рендер через `textContent` (без innerHTML)
- live у браузері: `E1: 4 rounds - 4/4 tests - reward 3.90` …,
  `coding: 5 episodes [4→5→4→4→4 rounds] - last mesh-compute 4/4 tests`
- лише JS/HTML-скло, Rust не змінювався; `cargo build -p fruttyfly-cli` з новими
  include_str! пройшов
- board ticket FF-33 `t-1797094445286562200` closed `done`

## FF-32 evidence (done 2026-12-12)

- **результат кодингу годує мозок:** замість сирого `policy.reinforce` раунд
  ставить `current_affordance = обраний arm` і викликає `apply_reward(reward)` -
  це baseline -> dopamine -> MBON-стимуляція **і** оновлення політики одним
  викликом (без подвійного оновлення)
- live: після 5 епізодів `/api/lab/state` -> **dopamine 0.388**; reward sums
  епізодів без змін `[3.9,3.8,3.8,3.9,3.9]`
- чесний скоуп: мозок *переживає* результат, але досі не обирає патч
- `cargo xtask verify` зелений
- board ticket FF-32 `t-1797094037424403800` closed `done`

## FF-31 evidence (done 2026-12-12)

- **сліпа фаза без повторів:** `sandbox::fallback_arms(applied)` - коли
  компіляційна помилка ховає імена тестів і кандидатів немає, пропонуються лише
  незастосовані arms (усі - тільки якщо застосовано все); чистий хелпер з тестами
- live 5 епізодів: rounds **[4,5,4,4,4] - без змін**; чесно: зайвий раунд дає
  деко́й у сліпій фазі, а не повтор, тож фікс правильний, але недостатній, щоб
  вирівняти криву
- `cargo xtask verify` зелений
- board ticket FF-31 `t-1797093436532753000` closed `done`

## FF-30 evidence (done 2026-12-12)

- **кілька епізодів + крива:** `POST /api/lab/coding {rounds, episodes}` - до 20
  епізодів підряд, політика переживає епізоди; відповідь містить per-episode
  summary (rounds, solved, reward_sum, tests) + детальні раунди останнього;
  сторінка лабу просить 5 епізодів і друкує криву
- live: rounds по епізодах **[4,5,4,4,4]**, reward_sum **[3.9,3.8,3.8,3.9,3.9]** -
  крива плоска; чесно: вимірюваного покращення між епізодами немає, бо роботу
  робить error-driven звуження кандидатів, а не значення bandit'а
- `cargo xtask verify` зелений
- board ticket FF-30 `t-1797092982358814800` closed `done`

## FF-29 evidence (done 2026-12-12)

- **залежності-мережа, не ланцюг:** fixed-тіло `dot` теж викликає `mul`, тож
  один зламаний `mul` блокує **два** патчі (`area`, `dot`)
- реальні `cargo test`: `[dot, area]` fixed, `mul` broken -> **0 passed**;
  `[dot, mul, area]` -> **3 passed / 1 failed** (`add`)
- live 10-round: **4 раунди -> 4/4**; нагороди `-0.1, +1, +2, +1`
- `cargo xtask verify` зелений
- board ticket FF-29 `t-1797092698047617500` closed `done`

## FF-28 evidence (done 2026-12-12)

- **без повторних патчів:** `sandbox::candidate_arms(failed_bugs, applied)` -
  arms для ще зламаних тестів мінус уже застосовані; чистий хелпер з тестами.
  Патч, заблокований залежністю, стає ефективним сам, коли залежність
  виправлено, тож виключати його безпечно
- live 10-round: **4 раунди -> 4/4**; нагороди `-0.1 -> +2.0 -> +1 -> +1`
  (мінус лише там, де компіляційна помилка ховала список тестів і кандидатів
  не було видно)
- `cargo xtask verify` зелений
- board ticket FF-28 `t-1797092481175652800` closed `done`

## FF-27 evidence (done 2026-12-12)

- **компіляційний баг:** `dot` тепер ill-typed (`sum::<f32>()` з функції `-> i32`);
  поки патч не застосовано, крейт не компілюється і жоден тест не запускається
- `run_tests`: якщо summary немає і cargo реально надрукував помилку ->
  `(0, BUGS.len(), без імен тестів, tail)`; error-driven набір кандидатів тоді
  відкочується на всі arms, а вже застосовані логічні патчі платять лише після
  фіксу компіляції
- реальні `cargo test` докази: unfixed -> **0**; `[dot, mul, area]` ->
  **3 passed / 1 failed** (`add`); усі -> **4 passed**
- live 10-round: **4 раунди -> 4/4**; нагороди `-0.1 -> +2.0 -> +1 -> +1`
  (фікс компіляції розблокував два тести одразу)
- `cargo xtask verify` зелений
- board ticket FF-27 `t-1797092104198244300` closed `done`

## FF-26 evidence (done 2026-12-12)

- **справжній diff патча в Rust:** `sandbox::line_diff(before, after)` - LCS,
  спільні рядки відкидаються, `-` видалені / `+` додані; 5 юніт-тестів
  (identical -> "", заміна, вставка, повний rewrite, хвіст)
- API віддає `diff` у кожному раунді, консоль лабу пише саме diff, а не весь source
- live 10-round: **4 раунди -> 4/4**; приклад раунду: `-    a - b` / `+    a + b`
- `cargo xtask verify` зелений
- board ticket FF-26 `t-1797091758839575100` closed `done`

## FF-25 evidence (done 2026-12-12)

- пісочниця виросла до **4 багів** (`mul`, `area` (залежить від `mul`), `add`,
  `dot` на зрізах) - 4 fix-arms + **1 деко́й**; епізод потребує чотирьох
  продуктивних патчів
- реальні `cargo test` докази: усі fixed -> **4 passed**; `[mul, area]` ->
  **2 passed / 2 failed** (add, dot); `[area]` -> **0** (залежність)
- live 10-round запит: **4 раунди -> 4/4**, без марних раундів (error-driven
  candidates працюють і на довшому епізоді)
- `cargo xtask verify` зелений
- board ticket FF-25 `t-1797091251846373100` closed `done`

## FF-24 evidence (done 2026-12-12)

- **муха читає вивід тестів:** після кожного раунду failing-тести
  (`tests::bug_N_fixed` з реального `cargo test`) звужують набір кандидатів до
  патчів, які ще можуть їх зачепити; `CapabilityPolicy::choose_from` робить
  ε-greedy вибір усередині цього набору (порожній набір -> усі arms)
- live 10-round: раунд 1 сліпий (mesh-compute), `failing [1,2]` -> далі лише
  mul/area arms; деко́ї отримали **count 0** (жодного повторного марного раунду),
  фінал **3/3**
- нові тести: `parse_failed_tests`, `arm_for_bug` (у fix-arm тесті),
  `choose_from` (restrict / empty fallback / exploit best)
- `cargo xtask verify` зелений
- board ticket FF-24 `t-1797090545133881600` closed `done`

## FF-23 evidence (done 2026-12-12)

- **waste-aware нагорода:** марний раунд (деко́й, повтор, патч із зламаною
  залежністю) тепер платить **-0.1**, а не 0; вдалий фікс - `+Δ` пройдених тестів;
  чистий хелпер `round_reward` покритий тестами
- **видимий патч:** кожен раунд повертає `fixed` (імена виправлених функцій) і
  поточний `source` пісочниці; вдалий фікс пише source у консоль лабу, а рядок
  статусу показує fixed-функції
- live 10-round запит: 5 раундів -> **3/3**; значення політики: фікси
  (mesh-compute/ui-panel/checkpoint) **+1.0**, деко́ї (vision-feed/console-log)
  **-0.1**
- `cargo xtask verify` зелений
- board ticket FF-23 `t-1797089754256436800` closed `done`

## FF-22 evidence (done 2026-12-12)

- продовження «муха кодить»: баги тепер **залежні**, як у реальному коді -
  fixed-тіло `area(w,h)` викликає `mul(w,h)`, тож патч `area` не платить, поки
  зламаний `mul`
- unit-доказ на реальному `cargo test`: проєкт з `area` fixed і `mul` broken ->
  **0/3** (залежний патч не дає нічого); `[mul, area]` -> **2 passed / 1 failed**
  (`add` ще зламаний); усі три -> 3/3
- live 10-round запит: 5 раундів -> **3/3**; порядок mesh-compute (+1 `add`),
  vision-feed 0, ui-panel (+1 `mul`), console-log 0, checkpoint (+1 `area`) -
  `area` заплатив лише після своєї залежності
- чесний скоуп без змін: політика над патчами, не генератор коду
- `cargo xtask verify` зелений
- board ticket FF-22 `t-1797088997152111300` closed `done`

## FF-21 evidence (done 2026-12-12)

- owner: «муху яка кодить треба» - FE-3 (один 5-arm раунд) розширено до
  справжнього багатокрокового coding-епізоду
- sandbox: 3 незалежні баги (`add`, `mul`, `clamp`), 3 з 5 affordance-arms
  фіксять рівно один баг кожен (0/2/4), 2 - декої; кожен раунд кумулятивний
  набір патчів пишеться під `target/fly-sandbox` (власний workspace), реальний
  `cargo test` виконується, нагорода = **Δ пройдених тестів** (декої/повтори = 0),
  епізод зупиняється на 3/3
- live, 6-round запит: 5 раундів - mesh-compute +1, vision-feed 0, ui-panel +1,
  console-log 0, checkpoint +1 → **3/3 tests passed**; політика вивчила arms
  0/2/4 по +1
- чесний скоуп: мозок - політика над патчами, не генератор коду; він вивчив,
  який патч лагодить який тест, не як писати патч
- `cargo xtask verify` зелений (fmt, clippy `-D warnings`, повний `cargo test`;
  sandbox додає 5 юніт-тестів, включно з реальним `cargo test` у пісочниці)
- board ticket FF-21 `t-1797088181551480200` closed `done`

## FF-18 evidence (done 2026-12-10)

- owner: what is the fly supposed to do? It walked straight and pinned at the
  walls instead of seeking food
- chemotaxis reflex in `Organism::tick`: odour sampled at the heading vs
  ±0.6 rad probes, bounded turn bias - a sensory reflex, not MB learning
- tests: `chemotaxis_points_at_the_stronger_side`, `fly_approaches_food_odour`
- measured: learn-bench reward 0.200 -> 2.800 and meals 4 -> 56; 1000-tick
  foraging now beats the random walk at every density and one row reaches
  "learning leads" (6 patches: 14.150 vs 13.250 frozen). The reflex, not
  learning, is the big win - stated honestly in RESEARCH §7.
- `cargo test --workspace`: **190 passed / 0 failed**; clippy clean
- board ticket FF-18 `t-1796905802572937000` closed `done`

## FF-19 evidence (done 2026-12-10)

- the lab keeps the fly between restarts: `POST /api/lab/checkpoint
  {action: save|load}` writes/reads the full v2 checkpoint at
  `target/lab-fly-checkpoint.json`, logs it to the console, and rejects
  unknown actions
- page buttons Save / Load; state test saves at t30, ticks to t70 and loads
  back to t30
- live on :9781: saved at t40, ticked to t100, load restored t40; `nuke`
  rejected with a clear error
- `cargo test --workspace`: **192 passed / 0 failed**; clippy clean
- board ticket FF-19 `t-1796908678354799500` closed `done`

## FF-20 evidence (done 2026-12-10)

- wasm ABI: `ff_train(ticks) -> reward` (the same `train_episode` as the
  server, capped at 10 000), alongside ff_init / ff_step / ff_state_json /
  ff_state_len
- tests: train before init is -1; after init the episode runs and the state
  tick equals the trained ticks
- page: "Wasm train 100" button; live: wasm tick 0 -> 100, reward 0.000 (no
  meal in that episode - reported honestly), 0 console errors
- `cargo xtask wasm`: 200 217 B
- `cargo test --workspace`: **194 passed / 0 failed**; clippy clean
- board ticket FF-20 `t-1796909170536703600` closed `done`

## WASM-PERF band (planned 2026-12-10)

Research: [`WASM_PERF_RESEARCH.md`](WASM_PERF_RESEARCH.md) - measured state
(Rust 1.100.1, wasm 200 217 B, wasm-opt 133 installed but hanging when spawned
from the OpenCode shell), five levers with hypotheses, and what is not
pursued (threads, memory64, relaxed SIMD).

Children on the board: **WASM-PERF-1** wasm release profile ·
**WASM-PERF-2** target features · **WASM-PERF-3** core hot path ·
**WASM-PERF-4** wasm-opt pipeline (spawn hang first).

**WASM-PERF-1 done (2026-12-10):** `[profile.wasm]` (fat LTO, 1 codegen unit,
`panic=abort`, opt 3, strip) wired into `cargo xtask wasm`: **200 217 -> 189 790 B
(-5.2 %)** and `ff_step(2000)` median **16.1 -> 14.6 ms** (noisy browser timing).

**WASM-PERF-2 done (2026-12-10):** `.cargo/config.toml` enables the stable wasm
feature set (`simd128`, `bulk-memory`, `nontrapping-fptoint`, `sign-ext`,
`multivalue`, `mutable-globals`): **190 303 B (+0.3 %)** but **13.5 ms** median
(~7.5 % faster). Cumulative: -5.0 % size, ~16 % faster (noisy).

**WASM-PERF-3 done (2026-12-10):** the brain reuses its per-step `external`
buffer and `kwta_in_place` uses O(n) selection on a copy kept in neuron order:
**187 754 B (-1.3 %)** and **13.3 ms** wasm median (marginal, noisy) while the
native bench went **83.8 -> 70.8 us/tick** (~15 %). Cumulative: -6.2 % size,
~17 % faster wasm (noisy).

**WASM-PERF-4 verdict (2026-12-10):** wasm-opt no longer hangs at spawn - it
runs, but for minutes on this module, and it writes its output only at the very
end, so the guarded 30 s step keeps falling back (plain artifact kept). Given
~280 s, `-O3` (binaryen 133) produced a valid artifact (instantiated and driven
in the browser): **188 719 -> 144 692 B (-23.4 %)** but `ff_step(2000)` median
**15.7 -> 19.6 ms (+25 %)** in the same tab - slower. **Not adopted**: the plain
LLVM artifact stays the served brain and the guarded wasm-opt step remains an
optional size knob. No further pass tuning (each run costs minutes).

## MESH-BRAIN band (planned 2026-12-10)

Owner: the fly should use the wgpu peer cluster and place its neurons on the
peers. Honest frame: the mesh round-trip is seconds-scale (FF-5 measured
6-19 s for one 8x64 slab), so full placement is a latency experiment, not a
speedup - the local brain stays the default and the fallback.

- **MB-1** placement map (populations -> peers, greedy fail-loud, local fallback)
- **MB-2** distributed forward (weight shards via `weights_matvec_block`,
  gather partial currents, assemble spikes, `max_err` vs local)
- **MB-3** mesh tick loop with a latency budget and an honest stop rule
- **MB-4** page view (which population lives where, latency, local/mesh toggle)

Epic **MB-0** on the board.

**MB-2 evidence (done 2026-12-10):** `fruttyfly mesh-forward` cuts
`FlyBrain::propagate_matrix()` (dense 105x105 from the connectome edges) into
one slab per population, uploads each slab to the hub weight store, runs one
`weights_matvec` group per population and assembles the verified partial
currents locally; the fly then runs its own k-WTA + fire and compares the spike
vector with the plain local brain.

- core: `Groups::population_ranges()` (ranges tile 0..TOTAL with no gaps) and
  `FlyBrain::propagate_matrix()` (tested equal to the sparse graph propagate)
- hub: `fruttyfly-hub::forward` (`slabs_from_matrix`, `shards_for`,
  `distributed_forward`, `assemble`, `ForwardReport`) with fake-transport tests
- live on 127.0.0.1:9999, seed 7, 1000-tick warm-up, 6 populations: every group
  complete, shards ran on peers #39 and #45, hub `max_err_model` 0.0,
  assembled-vs-local `max_err` 0.0 (horizon 1e-2), spike vector identical
  (0 differing), **34.5 s per distributed tick** vs ~173 us local propagate
  (debug) - latency, exactly as the band frame says
- APL (one neuron) stays local: a one-row slab is a single task, and the hub
  returns no group id for single-shard tasks
- honest limit: the `weights_matvec_block` lane cannot carry this today - the
  hub keeps only `max_err_model` for block tasks (no per-item partial vectors
  in group results) and routes block tasks to browser peers only. The block
  body helper stays in `fruttyfly-hub::ops` for lanes that do not need values.
- 207 tests / 0 failed, clippy `-D warnings` clean, fmt clean

**MB-3 evidence (done 2026-12-10):** the mesh brain is a lab toggle with an
honest latency budget and a stop rule.

- core split: `FlyBrain::external_drive` + `FlyBrain::finish_step` (the mesh
  takes the drive and the spike vector and returns the complete currents) and
  `Organism::prepare_mesh_tick` / `complete_mesh_tick`; a test proves the split
  tick equals the plain tick.
- lab: `MeshBrain` knobs (`enabled`, `budget_ms` default 120 000, `shards`,
  `wait_secs`) plus counters in the snapshot; `POST /api/lab/mesh` toggles and
  `POST /api/lab/mesh/tick` prepares under the lock, runs the hub round on
  `spawn_blocking`, applies under the lock and discards a stale round; auto
  life pauses for a mesh tick.
- stop rule: two budget overruns or two failed rounds latch the mesh off and
  the next calls fall back to local ticks.
- live on the :9999 hub (new lab on :9783; the old :9781 lab stayed up): mesh
  ticks of 34.6-43.3 s = **0.023-0.029 ticks/s** vs up to 200 ticks/s local,
  assembled `local_err` 0.0 on every round; with a 1 000 ms budget two rounds
  latched the mesh off ("latency budget 1000 ms exceeded twice") and the third
  call ran a local tick.
- 218 tests / 0 failed, clippy `-D warnings` clean, fmt clean; Rust share
  96.09%

**MB-4 evidence (done 2026-12-10):** the lab page has a mesh-brain panel.

- toggle Mesh brain on/off (`POST /api/lab/mesh`) with the honest counters
  (last/mean round ms, ticks/s, budget, rounds/ok/overruns, stop latch)
- Mesh tick button runs one distributed tick through `POST /api/lab/mesh/tick`
  and shows the mode, wall time, ticks/s and local_err; the button is disabled
  while the round runs
- placement list from `/api/lab/mesh`: every population with its peer id (or
  "local brain"), refreshed with the mesh poll
- the wasm panel is untouched and stays the local comparator
- live in the in-app browser on the :9999 hub: 0 console errors, placement
  sensory/mbon/apl/motor -> #39 and kenyon/dan/heading -> #45, toggle on/off
  works, one UI mesh tick took 59.7 s = 0.017 ticks/s with local_err 0
- 218 tests / 0 failed, clippy `-D warnings` clean, fmt clean; Rust share
  95.60% (the UI glue grew)

## FF-9 evidence (done 2026-12-11)

- **Owner license decision:** import only the FlyWire connectivity release
  (Zenodo 10676866, **CC BY 4.0**); FlyWire data products (annotations, cell
  types, neuropil labels) are **CC BY-NC 4.0** and are not imported. No
  FlyWire data lives in the repo - a local file under `data/` feeds an
  importer later.
- `fruttyfly-core::flywire`: `FlywireSubset` schema (`source`, `neurons`
  root ids, `connections` with synapse counts, `dt_ms`) with a license gate,
  validation (unique root ids, known endpoints, synapses > 0) and
  `to_connectome_config(weight_per_synapse)` - parallel rows between the same
  pair are summed, root ids become `flywire:<root_id>` neurons with role
  `flywire`, so the result is a plain `ConnectomeConfig`.
- 8 tests: license rejection, aggregation, connectome build, duplicate root,
  unknown endpoint, zero synapses, bad weight factor, JSON roundtrip.
- Decision + schema recorded in `docs/RESEARCH.md` §10; TZ/CONCEPT updated.

## FF-10 evidence (done 2026-12-11)

- remote `origin` = `github.com/platinoff/gsv-fruttyfly`, **public** (MIT), `main`
  pushed and tracking `origin/main`
- `.github/workflows/ci.yml`: ubuntu-latest + windows-latest, permissions
  `contents: read`, concurrency cancel-in-progress, fmt / clippy `-D warnings`
  / `cargo test --workspace`; `RUSTUP_TOOLCHAIN: stable` is set **only in CI**
  (the local `rust-toolchain.toml` GNU pin is untouched)
- GitHub Actions run `48737098438` **success**: ubuntu-latest 1m9s,
  windows-latest 2m53s

## Working agreements

- One ticket per session slice; claim on the board, close with command evidence.
- Gates before every close: `cargo xtask verify`.
- Never mix products in one commit.
- Hub/`:8091`/tokens/remotes are owner boundaries - fail-open, never force.

## Next band (2026-12-12) - tuning queue

Owner pick 2026-12-12: continue per the updated plans. Source and live numbers:
[`TUNING_RESEARCH_2026-12-12.md`](TUNING_RESEARCH_2026-12-12.md) §5.

| Ticket | What | Why |
|---|---|---|
| FF-34 | Order the blind-phase fallback by descending policy value (+ test) | R2: the learned-bad decoy can be tried first in index order - exactly the wasted round |
| FF-35 | Reward 0 for the unknown compile-error round; `-0.1` only for repeats or a tested failing decoy | R3: a correct patch applied while compilation is blocked is not wasted |
| FF-36 | Page requests 3 coding episodes + in-flight button state | R1: 5 episodes is ~90 s of blocking with no feedback |
| FF-37 | Re-measure the 5-episode curve after FF-34/35; keep or revert with numbers | No claim without the measurement |

Not in the queue: brain size / KC sparse / LIF parameters (no evidence), more bandit
heuristics on top of candidate pruning, any speculative/MTP path.

## Next band (2026-12-12) - completeness band (FF-38..FF-41)

Research pass over the current app state (code, API surface, page wiring, CLI,
TZ/CONCEPT/RESEARCH) after FF-37, before picking the queue. Honest inventory:

**Complete (do not redo):** spiking brain + MB learning + policy, per-population
LIF, checkpoint v2 (reproduces the next tick), world/body/foraging + chemotaxis,
hub wires (join/poll/chunk/register/weights_matvec), mesh KC->MBON compute,
distributed mesh-forward, mesh-brain tick with budget/stop-rule, wasm brain in the
page (init/step/train/state), lab ticker + speed slider + fps + adaptive polling,
SSE console, spike raster, sandbox terminal, multi-step coding episodes with an
honest reward, 226 tests.

**Gaps found:**
| Gap | Where | Why it matters |
|---|---|---|
| Reset cannot take a seed from the page; learning cannot be toggled | `web/app.js` sends `{}`; no `/api/lab/learning` route | Determinism and the learning-vs-frozen A/B are the product's core questions and stay CLI-only or fixed |
| The FlyWire subset schema has no CLI path | `fruttyfly connectome` only prints the layout | FF-9 shipped the schema; the owner cannot run the experiment without writing code |
| The two research instruments are terminal-only | `learn-bench` / `foraging-bench` exist in core | The lab should show the same verdicts the CLI prints |
| Connectome JSON round-trip lives in core only | no lab endpoint / CLI | Import/export is implemented and tested but unreachable |

Ranked queue (value / effort):

| Ticket | What | Why |
|---|---|---|
| FF-38 | Lab: seed input on Reset + `POST /api/lab/learning` toggle (learning on/off, visible in the panel) | The observatory must be able to reproduce a run and freeze learning |
| FF-39 | `fruttyfly connectome import-flywire <file> [--weight-per-synapse W] [--json]` | Completes the owner decision of FF-9 into a runnable experiment |
| FF-40 | Lab benchmark panel: `POST /api/lab/bench {kind, seeds, ticks, episodes}` running LearnBench/ForagingBench on `spawn_blocking` + verdict rows in the page | The research instruments become visible where the fly lives |
| FF-41 | Lab connectome export/import (download JSON, paste import) | Round-trip exists in core and is unreachable |

Not in the queue: wasm ABI additions (`ff_train` already exists; the page comparator is
honest as-is), brain size changes, any quality claim.

Band closed 2026-12-12: FF-38 `a354a04` · FF-39 `be791dc` · FF-40 `a5ddfa2` ·
FF-41 `34b8cbe` · FF-42 `040c41b` (checkpoint export/import) - all browser-verified,
246 tests green.

