# WASM perf research - a faster fly (2026-12-10)

Audience: the WASM-PERF tickets. Everything here is either measured on this
box or marked as a hypothesis to measure. No quality claims.

## Measured state

| What | Value |
|---|---|
| Toolchain | `rustc` / `cargo` **1.100.1** (2026-11-25), target `wasm32-unknown-unknown` installed |
| wasm artifact | **200 217 B** (`cargo xtask wasm`, release build of `fruttyfly-wasm`) |
| wasm-opt | Binaryen **133** at `/ucrt64/bin/wasm-opt` |
| Release profile | none - the default release profile
| Target features | none configured (`.cargo/config.toml` has only the xtask alias) |
| wasm-opt in the pipeline | none - `cargo xtask wasm` only builds and copies |

**Environment quirk found while researching:** `wasm-opt` hangs when spawned
from the OpenCode shell on this box (0 % CPU, stdin redirected, and the
process cannot be reaped from the same shell). It is installed and reports
version 133, so the fix is to debug the spawn (or run it from a normal
terminal) - tracked as a ticket, not a reason to skip the optimisation.

## Levers, in expected order of effect

1. **Target features** (`-C target-feature=...` for `wasm32-unknown-unknown`):
   `+simd128` (LLVM auto-vectorises the neuron loops), `+bulk-memory`,
   `+nontrapping-fptoint`, `+sign-ext`, `+multivalue`, `+mutable-globals`,
   `+reference-types`, `+extended-const`.
   *Hypothesis:* fewer instructions per tick, same semantics. Must be verified
   by the ABI tests plus the browser benchmark after the build.
2. **Release profile for the wasm build**: `lto = "fat"`, `codegen-units = 1`,
   `panic = "abort"`, `opt-level = 3` (or `s` for size), `strip = "debuginfo"`.
   *Hypothesis:* smaller and faster; costs build time.
3. **wasm-opt 133** (`-O3` with the matching `--enable-*` flags): Binaryen
   passes on top of LLVM. *Hypothesis:* 10-25 % size cut and some speed.
4. **Hot path in `fruttyfly-core`**: `FlyBrain::step` allocates a fresh
   `external` vector every tick, and `kwta_in_place` sorts all 64 KC currents
   to keep 8. Replace with a reusable buffer and a partial selection.
   *Hypothesis:* the biggest single speedup; also helps the native lab.
5. **Browser side**: keep the wasm instance warm (we already reuse it) and
   benchmark `ff_step(2000)` before/after each change.

## Not pursued

- **Threads / atomics**: needs shared memory plus COOP/COEP headers; the lab
  is loopback-only and the fly is one organism - no benefit yet.
- **memory64, exception handling, GC**: not stable for this target in the
  pinned toolchain; revisit when they are.
- **relaxed SIMD**: requires nightly (`-Z`), and the product builds on the
  pinned stable toolchain.

## Measurement protocol (every ticket)

1. `cargo xtask wasm` - record the artifact size.
2. Browser: reload the lab, run `ff_step(2000)` three times, keep the median
   (the artifact is served from disk, so a rebuild is picked up on reload).
3. `cargo test` + `cargo xtask loc` before the commit.

## Results

| Ticket | Change | wasm size | `ff_step(2000)` median |
|---|---|---|---|
| baseline | - | 200 217 B | 16.1 ms (3 runs, noisy) |
| WASM-PERF-1 | `[profile.wasm]`: fat LTO, 1 codegen unit, `panic=abort`, opt 3, strip | **189 790 B** (-5.2 %) | **14.6 ms** (~9 %, noisy) |
| WASM-PERF-2 | target features: simd128, bulk-memory, nontrapping-fptoint, sign-ext, multivalue, mutable-globals | **190 303 B** (+0.3 %) | **13.5 ms** (~7.5 %, noisy) |
| WASM-PERF-3 | core hot path: reused `external` buffer + O(n) k-WTA selection | **187 754 B** (-1.3 %) | **13.3 ms** (~marginal, noisy; native bench 83.8 -> 70.8 us/tick) |
| WASM-PERF-4 | `wasm-opt -O3` step wired into `cargo xtask wasm` with a 30 s deadline and fail-open fallback | not measurable here: wasm-opt fails/hangs when spawned from this shell | - |

Cumulative after WASM-PERF-3: 200 217 -> 187 754 B (-6.2 %) and
16.1 -> 13.3 ms (~17 %, browser timing is noisy).
