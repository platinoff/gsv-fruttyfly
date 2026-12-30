# Security — gsv-fruttyfly

Honest status as of the 2026-12-18 audit (docs band, `linux-port`). This is a
small research organism for a trusted home box, not a hardened internet
service. Findings are stated without exploit detail; fixes land as their own
bands.

## Posture today

- **No secrets in the tree.** No `.env`, keys or tokens are tracked; `data/`
  is gitignored. The hub needs no credential from this client.
- **Dependencies:** `cargo deny check advisories` is clean (2026-12-18, no
  `deny.toml` in tree yet, default config). `cargo-audit` was not installed
  on the audit box, so RUSTSEC coverage is via cargo-deny's advisory DB.
  Direct deps are few: serde/serde_json, tokio, axum, clap, ureq (no TLS
  features), base64, sha2, getrandom (LAN token entropy). Core depends on serde only.
  Update 2026-12-28 (T8, cargo-deny 0.22.3): `deny.toml` (in tree since
  the 2026-12-18 dep-health band) now pins
  `advisories.unmaintained = "all"` and `unsound = "all"` explicitly,
  because cargo-deny 0.22.0 narrowed the `unmaintained` default from
  `all` to `workspace` and added `unsound` defaulting to `workspace` —
  an empty `[advisories]` would silently stop reporting transitive
  findings. Measured per graph with 0.22.3 before and after the pin:
  `cargo deny --target <triple> check advisories` is `advisories ok`
  (0 unmaintained, 0 unsound, 0 vulnerabilities, 0 yanked) on both
  windows-gnu and linux-gnu, before and after; the pin opened no new
  findings and no ignores were added. `check licenses bans` is
  `bans ok, licenses ok` on both graphs (duplicate-version and
  unmatched-allowance warnings only). The gate deny step remains
  licenses/bans only; advisories stay visible for the rustsec/OSV radar,
  and the gate prints the installed cargo-deny version against the
  0.22.3 pin (warns, does not fail, on mismatch).
- **Unsafe:** none in product logic. The only `unsafe` tokens are
  `#[unsafe(no_mangle)]` exports in `fruttyfly-wasm` (raw ABI, by design).
- **Listeners:** the web lab binds loopback (`127.0.0.1:9781`) by default.
  `--allow-lan` binds all interfaces and then always requires a token
  (explicit `--token` or an auto-generated per-session one); `/api/*` is
  gated by `require_token`, the page itself stays open so the token can be
  entered. Hub traffic is plain HTTP to `127.0.0.1:9999` (fail-open).
- **Unwrap/expect:** present in lab API/state and CLI paths (mostly lock
  poisoning and invariant asserts); a poisoned lock or broken invariant
  panics that task rather than degrading. No unwrap-driven memory unsafety.

## Known weaknesses (accepted for now, fix candidates)

1. ~~Auto-generated LAN token is weak~~ **Fixed 2026-12-18:**
   `generate_token()` now draws 128 bits from the OS CSPRNG (`getrandom`)
   and fails closed (refuses LAN mode) if entropy is unavailable, instead
   of deriving the token from wall-clock nanos + pid.
2. **Token travels in the URL** (`?token=…` is printed at startup and
   accepted as a query parameter): it can land in browser history and logs.
   The `x-fruttyfly-token` header is the better path; consider dropping the
   query form.
3. ~~Token comparison is not constant-time~~ **Fixed 2026-12-18:**
   `require_token` compares via a constant-time-ish `token_eq`.
4. **No TLS anywhere.** Hub and lab are plain HTTP; fine on loopback,
   observable on LAN. Do not expose `--allow-lan` beyond a trusted network,
   and never port-forward the lab or the hub.
5. **No request body limit** is set explicitly on the lab API (axum
   defaults apply); checkpoint/connectome imports read local files chosen
   by the operator — treat imported JSON as untrusted input of bounded size.

## Recommendations

- OS-entropy session token + constant-time compare (one small band).
- ~~Add a `deny.toml` and run `cargo deny check` in the gate~~ Done
  2026-12-18 (licenses/bans per graph in `cargo xtask gate`); advisories
  scope pinned 2026-12-28 (T8, see above). Still open: install
  `cargo-audit` in CI as a second radar.
- Keep the loopback default; document `--allow-lan` as trusted-LAN only
  (done in README).

## Reporting

This is a personal ecosystem project: report issues to the owner directly
(GitHub `platinoff/gsv-fruttyfly`, private). No bounty, no SLA — but the fly
appreciates it.

**T3 update — 2026-12-29:** `.config/nextest.toml` pins
`nextest-version = "0.9.150"`, the security floor for cargo-nextest
(RUSTSEC-2026-0412 / GHSA-vc25-qg58-w57c: 0.9.125..=0.9.149 allow
arbitrary code execution via a malicious portable recording under the
experimental record feature; fixed in 0.9.150). Older nextest refuses
to run in this repo (exit 92). The floor only moves up. sccache, if
used, must be 0.23.0+ (GHSA-cq5h-xgh7-v798 / GHSA-gr75-9mh4-3p26,
sccache-dist path traversal, fixed in 0.23.0; dist not enabled before
upgrade); sccache is not installed or configured by this repo.
