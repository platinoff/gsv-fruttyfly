# gsv-fruttyfly

![gsv-fruttyfly: a digital fruit fly with a spiking brain in the GSV ecosystem](docs/assets/hero.svg)

A small digital fruit fly living in the GSV ecosystem: a spiking brain with
mushroom-body learning, a body in a world, wires to the GSV hub and mesh
devices, and a web lab where you can watch *why* it learns.

![Architecture: web lab and CLI over fruttyfly-core, hub client to the GSV hub mesh, wasm brain](docs/assets/architecture.svg)

**Status (2026-12-18): bands FF-0…FF-10 largely landed** — organism, hub
client with live mesh wires, web lab v2, CLI benches/checkpoints, wasm
brain, FlyWire-subset import. `cargo test` is green (**246 tests**); the
hub is fail-open, so the fly lives locally with no hub at all. Band plan
and evidence: [`docs/PLAN.md`](docs/PLAN.md).

## What it is

- a **spiking-circuit model** of a fly brain: sensory receptors, 64 Kenyon
  cells with a `k`-winners-take-all olfactory code, 8 MBONs, 4 dopaminergic
  neurons, a compass ring and motor neurons (105 neurons, 243 synapses);
- an **embodied organism**: a body walking a 2D arena, food patches that
  smell, energy, meals;
- a **learner**: three-factor plasticity (`pre × post × dopamine`) on the
  Kenyon→MBON synapses, plus a bandit policy over GSV affordances
  (`mesh-compute`, `vision-feed`, `ui-panel`, `console-log`, `checkpoint`);
- **wired to GSV**: a hub client for the real `/api/wgpu/*` surface, and a web
  lab + CLI console that show every decision.

## What it is not

Not a whole-brain replica of the 139k-neuron FlyWire connectome, not a claim
about insect consciousness, and not a product-quality fly simulator. The
boundaries are stated in [`docs/CONCEPT.md`](docs/CONCEPT.md).

## Quick start (MSYS2 bash, this box)

```bash
export PATH="/c/Users/plati/.cargo/bin:$HOME/.cargo/bin:/ucrt64/bin:/usr/bin:$PATH"
unset RUSTUP_TOOLCHAIN CARGO_TARGET_DIR
cd /s/rust/gsv-fruttyfly

cargo xtask verify        # fmt check + clippy -D warnings + tests
cargo xtask wasm          # build the browser brain -> web/fruttyfly_wasm.wasm
cargo xtask loc           # Rust-first line audit

cargo run -p fruttyfly-cli -- connectome
cargo run -p fruttyfly-cli -- run --ticks 300 --train
cargo run -p fruttyfly-cli -- bench --ticks 5000
cargo run -p fruttyfly-cli -- learn-bench --seeds 5 --ticks 3000
cargo run -p fruttyfly-cli -- foraging-bench --seeds 5 --episodes 10 --ticks 300
cargo run -p fruttyfly-cli -- fly --watch --count 3
cargo run -p fruttyfly-cli -- checkpoint save --out target/fly.json --ticks 500
cargo run -p fruttyfly-cli -- checkpoint load --input target/fly.json --ticks 100
cargo run -p fruttyfly-cli -- mesh --join --polls 2
cargo run -p fruttyfly-cli -- mesh-compute --shards 2
cargo run -p fruttyfly-cli -- lab --port 9781     # open http://127.0.0.1:9781/
```

## Layout

| Path | What |
|------|------|
| `crates/fruttyfly-core` | brain, connectome, circuits, learning, body, world, organism, checkpoints |
| `crates/fruttyfly-hub` | GSV hub client: transport seam, wire bodies, weight chunks, mesh summary |
| `crates/fruttyfly-lab` | axum web lab + shared state + console ring |
| `crates/fruttyfly-cli` | the `fruttyfly` binary (run / train / mesh / lab / connectome / fly) |
| `crates/fruttyfly-wasm` | raw-ABI wasm brain for the browser (no wasm-bindgen) |
| `crates/fruttyfly-xtask` | `cargo xtask verify / wasm / loc` |
| `web/` | thin HTML/JS glue for the lab (no framework, no npm) |
| `docs/` | concept, TZ, research, architecture, plan, handoff |

## Gates

- `cargo fmt --all -- --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test` - **246 tests**, 0 failed
- `cargo xtask wasm` - wasm32-unknown-unknown artifact
- Rust-first ratio: **95.30%** of code lines (`.rs` / `.rs + .js + .json`,
  `cargo xtask loc`; docs/SVG are not code lines, the thin margin is the
  lab's `web/app.js` glue)

## GSV wiring

The fly talks to the hub over plain HTTP on the box (`127.0.0.1:9999`):

`GET /api/health` · `GET /api/wgpu/mesh` · `POST /api/wgpu/peer/join` ·
`POST /api/wgpu/task/enqueue|poll|result` · `POST /api/wgpu/weights/chunk` ·
`POST /api/wgpu/weights/register_tensor` · `GET /api/wgpu/weights/chunk/raw`

Mesh ops available to the fly: `matmul64`, `matvec`, `matvec_shard`,
`mlpblock`, `layernorm`, `softmax`, `minilm`, `weights_matvec`,
`weights_matvec_block`.

## Security

Loopback by default; `--allow-lan` always requires a token and is
trusted-LAN only (plain HTTP, no TLS). No secrets in the tree, no
`unsafe` in product logic, `cargo deny check advisories` clean at the
2026-12-18 audit. Known weaknesses (weak auto-generated LAN token, token
in URL) and recommendations: [`SECURITY.md`](SECURITY.md).

## Docs

[`CONCEPT.md`](docs/CONCEPT.md) · [`TZ.md`](docs/TZ.md) ·
[`RESEARCH.md`](docs/RESEARCH.md) · [`ARCHITECTURE.md`](docs/ARCHITECTURE.md) ·
[`PLAN.md`](docs/PLAN.md) · [`HANDOFF_NEW_SESSION.md`](docs/HANDOFF_NEW_SESSION.md)

MIT license.
