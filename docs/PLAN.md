# Plan - gsv-fruttyfly bands

Tickets live on the GSV hub board with `product=gsv-fruttyfly`. This file is
the local mirror of the band plan; the board is the queue.

Legend: ✅ done · 🔄 in progress · ⬜ open · 🔒 owner-gated

| Band | Ticket | Scope | Depends on |
|---|---|---|---|
| **FF-0** | FF-0 | ✅ Register product, workspace scaffold (6 crates), core organism, hub client, lab, CLI, wasm ABI, xtask, docs, gates | - |
| **FF-1** | FF-1 | ✅ Brain core hardening: connectome JSON import/export, per-population LIF params, spike-raster ring, `fruttyfly bench`, circuit tests (APL, DAN, odour separation) | FF-0 |
| **FF-2** | FF-2 | Learning quality: eligibility variants, dopamine compartments, learning-vs-random-walk benchmark, full-state checkpoint (membrane + traces) | FF-1 |
| **FF-3** | FF-3 | Foraging benchmark: fixed seeds, food-count variants, reward curve report, honest "does it learn?" verdict | FF-2 |
| **FF-4** | FF-4 | Hub live wires: join as `fruttyfly-sim`, mesh snapshot, lease refresh, poll loop; CLI `mesh --join`; live fail-open proof | FF-0 |
| **FF-5** | FF-5 | Mesh compute backend: chunk upload → register tensor → `weights_matvec` KC→MBON → max_err vs local; bootstrap probe op; local-vs-mesh benchmark | FF-4 |
| **FF-6** | FF-6 | Web lab v2: SSE console, spike raster, live mesh panel, affordance controls, LAN token option | FF-0 |
| **FF-7** | FF-7 | WASM brain in the page: instantiate `fruttyfly_wasm.wasm`, client-side stepping, ABI tests, no wasm-bindgen | FF-6 |
| **FF-8** | FF-8 | CLI polish: `checkpoint save/load`, `fly --watch`, consistent `--json`, exit codes, shell examples | FF-1 |
| **FF-9** | FF-9 | 🔒 Connectome import: FlyWire subset schema + license decision (CC BY-NC 4.0 data) | owner |
| **FF-10** | FF-10 | 🔒 Remote + CI: create `github.com/platinoff/gsv-fruttyfly`, push, CI workflow (`RUSTUP_TOOLCHAIN: stable`) | owner |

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

## Working agreements

- One ticket per session slice; claim on the board, close with command evidence.
- Gates before every close: `cargo xtask verify`.
- Never mix products in one commit.
- Hub/`:8091`/tokens/remotes are owner boundaries - fail-open, never force.
