# AGENTS.md - gsv-fruttyfly (portable plugin)

This tree is a **portable plugin** of the rust-folder environment (`S:/rust`).
GSV is the mother hub (`S:/rust/GSV`); this product is `S:/rust/gsv-fruttyfly`.

## Global first

1. Read `S:/rust/GSV/AGENTS.md` and
   `S:/rust/GSV/docs/gsv/GSV_AGI_PATH.md` before any product work.
2. Then read this product's
   [`docs/HANDOFF_NEW_SESSION.md`](docs/HANDOFF_NEW_SESSION.md) and
   [`docs/NEXT_SESSION_PROMPT.md`](docs/NEXT_SESSION_PROMPT.md).
3. Local rules below cover **this product only**.

## Product facts

| What | Value |
|------|-------|
| Product id | **`gsv-fruttyfly`** (folder `S:/rust/gsv-fruttyfly`, crates `fruttyfly-*`) |
| Kind | Rust workspace, `edition 2021`, MIT |
| Role | digital fly organism: spiking brain + mushroom-body learning + GSV mesh wires + web lab |
| Ports | web lab `:9781` (loopback by default, `--allow-lan` to open) |
| Hub | `http://127.0.0.1:9999` (`--hub` overrides) |
| Test | `cargo xtask gate` (fmt → clippy `-D warnings` → test → deny → ratio ≥95%, timed, fail-fast); quick loop `cargo xtask verify` |
| Extra gates | `cargo xtask wasm` · `cargo xtask loc` |
| Ratio | Rust **95-100%** (scaffold: 95.0% of code lines) |

## Shell

MSYS2 bash only, never PowerShell:

```bash
export PATH="/c/Users/plati/.cargo/bin:$HOME/.cargo/bin:/ucrt64/bin:/usr/bin:$PATH"
unset RUSTUP_TOOLCHAIN CARGO_TARGET_DIR
cd /s/rust/gsv-fruttyfly
```

`rust-toolchain.toml` pins `stable-x86_64-pc-windows-gnu` (the box's MSYS2
toolchain). Hosted CI may set `RUSTUP_TOOLCHAIN: stable` - CI-only exception,
never a local shell setting.

## Rules

- **Rust-first, max Rust architecture.** Allowed source formats: `.rs`,
  `.md`, `.mdc`, `.json`, `.js`, `.wasm`; UI glue may add `.html`/`.css` under
  `web/` like GSV's `ui/`. No Python, no Node/npm.
- **Core stays dependency-light** (`serde` only). Network lives in
  `fruttyfly-hub`; web surface in `fruttyfly-lab`; wasm ABI in
  `fruttyfly-wasm`.
- **Hub is fail-open.** A missing hub must never stop the fly from living
  locally; callers get `Result` and degrade.
- **No secrets.** No tokens, no `.env`, no keys in the tree. `data/` is
  gitignored.
- **Sandbox stays GSV.** Folder-scope MCP only (never User scope), no tunnel,
  no `:8091` off-box, no second `gsv-server`.
- **Determinism is a contract.** Same seed → same wiring, spikes, trajectory
  and learning. Never introduce wall-clock or OS entropy into `fruttyfly-core`.
- **Honest biology.** Every simplification is documented in
  `docs/RESEARCH.md`; no image→answer or quality claims.
- Work stays inside the Rust environment (this repo tree + `target/`).

## Do not

- `git add -A`; stage `target/`, `web/fruttyfly_wasm.wasm`, `data/*`.
- Copy the GSV VDT kit (`.agents/skills/`, generic `.cursor/rules/`) here.
- Run a second `gsv-server` or User-scope MCP.
- Add a Python or npm toolchain "just for the UI".
