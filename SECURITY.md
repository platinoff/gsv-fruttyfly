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
- Add a `deny.toml` (advisories + licenses + bans) and run
  `cargo deny check` in the verify gate; install `cargo-audit` in CI.
- Keep the loopback default; document `--allow-lan` as trusted-LAN only
  (done in README).

## Reporting

This is a personal ecosystem project: report issues to the owner directly
(GitHub `platinoff/gsv-fruttyfly`, private). No bounty, no SLA — but the fly
appreciates it.
