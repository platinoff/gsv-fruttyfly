//! `cargo xtask <task>` - the product's own build gates.
//!
//! - `gate`   - the one band gate: fmt check -> clippy `-D warnings` -> tests
//!   -> cargo-deny (licenses+bans, both graphs) -> Rust ratio >= 95%, each
//!   step timed, fail-fast, nonzero exit on the first failure;
//! - `verify` - fmt check, clippy `-D warnings`, tests (the quick loop);
//! - `wasm`   - build the browser brain and copy it into `web/`;
//! - `loc`    - print the Rust-first line audit.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{exit, Command};
use std::time::Instant;

fn main() {
    let task = std::env::args().nth(1).unwrap_or_else(|| "verify".into());
    let ok = match task.as_str() {
        "gate" => gate(),
        "verify" => verify(),
        "wasm" => wasm(),
        "loc" => loc(),
        other => {
            eprintln!("unknown task `{other}` (gate | verify | wasm | loc)");
            false
        }
    };
    if !ok {
        exit(1);
    }
}

fn sh(program: &str, args: &[&str]) -> bool {
    println!("$ {program} {}", args.join(" "));
    match Command::new(program).args(args).status() {
        Ok(s) if s.success() => true,
        Ok(s) => {
            eprintln!("exit {s}");
            false
        }
        Err(e) => {
            eprintln!("spawn {program}: {e}");
            false
        }
    }
}

/// The band gate (canon order). Fail-fast: on weak hardware there is no
/// point compiling tests when fmt already failed. Every step is timed so
/// the summary shows where the minutes actually go.
fn gate() -> bool {
    type Step = (&'static str, fn() -> bool);
    let steps: [Step; 5] = [
        ("fmt", || sh("cargo", &["fmt", "--all", "--", "--check"])),
        ("clippy", || {
            sh(
                "cargo",
                &["clippy", "--all-targets", "--", "-D", "warnings"],
            )
        }),
        ("test", || sh("cargo", &["test", "--workspace"])),
        ("deny", deny),
        ("ratio", || {
            let share = loc_share();
            println!("rust share {share:.2}% (gate >= 95%)");
            share >= 95.0
        }),
    ];
    let total = Instant::now();
    for (name, step) in steps {
        let started = Instant::now();
        let ok = step();
        println!(
            "gate: {name:<6} {} {:.2}s",
            if ok { "PASS" } else { "FAIL" },
            started.elapsed().as_secs_f64()
        );
        if !ok {
            println!(
                "gate: FAIL at {name} (total {:.2}s)",
                total.elapsed().as_secs_f64()
            );
            return false;
        }
    }
    println!("gate: PASS (total {:.2}s)", total.elapsed().as_secs_f64());
    true
}

/// Pinned cargo-deny version (T8): deny.toml advisories scope is written
/// against 0.22.3 semantics; other versions still run, but the gate says
/// so out loud instead of silently checking with different defaults.
const CARGO_DENY_PIN: &str = "0.22.3";

/// Installed cargo-deny version string (`cargo-deny 0.22.3` -> `0.22.3`).
fn deny_version() -> Option<String> {
    let out = Command::new("cargo")
        .args(["deny", "--version"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .last()
        .map(str::to_string)
}

/// cargo-deny licenses+bans per shipping graph (deny.toml `[graph]`).
/// A missing cargo-deny is a loud SKIP, not a failure: the tool is an
/// owner-box install decision, and the gate must stay runnable without it.
/// When present, its verdict is hard; a version other than the pin only
/// warns, it does not fail the gate.
fn deny() -> bool {
    let Some(version) = deny_version() else {
        println!("gate: deny SKIP (cargo-deny not installed; owner decision)");
        return true;
    };
    if version == CARGO_DENY_PIN {
        println!("gate: cargo-deny {version} (pinned)");
    } else {
        println!(
            "gate: cargo-deny {version} WARNING (pin is {CARGO_DENY_PIN}; \
             advisories scope semantics may differ)"
        );
    }
    ["x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu"]
        .iter()
        .all(|target| {
            sh(
                "cargo",
                &["deny", "--target", target, "check", "licenses", "bans"],
            )
        })
}

fn verify() -> bool {
    sh("cargo", &["fmt", "--all", "--", "--check"])
        && sh(
            "cargo",
            &["clippy", "--all-targets", "--", "-D", "warnings"],
        )
        && sh("cargo", &["test"])
}

fn wasm() -> bool {
    const ARTIFACT: &str = "target/wasm32-unknown-unknown/wasm/fruttyfly_wasm.wasm";
    const OPTIMISED: &str = "target/wasm-opt.wasm";
    const DEST: &str = "web/fruttyfly_wasm.wasm";
    if !sh(
        "cargo",
        &[
            "build",
            "-p",
            "fruttyfly-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm",
        ],
    ) {
        return false;
    }
    let src = if wasm_opt(ARTIFACT).is_some() {
        println!("wasm-opt -O3 applied");
        OPTIMISED
    } else {
        println!("wasm-opt skipped (missing, failed or timed out) - plain artifact kept");
        ARTIFACT
    };
    match std::fs::copy(src, DEST) {
        Ok(bytes) => {
            println!("copied {bytes} B -> {DEST}");
            true
        }
        Err(e) => {
            eprintln!("copy {src} -> {DEST}: {e}");
            false
        }
    }
}

/// Run `wasm-opt -O3` with a hard deadline.
///
/// wasm-opt can hang on this box (spawned from some shells it sits at 0 % CPU
/// forever), and a build gate must never hang with it: after 30 s the child is
/// killed and the caller keeps the plain LLVM artifact (fail-open).
///
/// Measured 2026-12-10: on this module `-O3` runs for minutes and only writes
/// its output at the end, so the 30 s deadline always falls back. Given ~280 s
/// it produced a valid artifact: 188 719 -> 144 692 B (-23.4 %) but
/// `ff_step(2000)` 15.7 -> 19.6 ms in the browser - slower. The plain artifact
/// stays the served brain; this step is an optional size knob.
fn wasm_opt(src: &str) -> Option<()> {
    const OUT: &str = "target/wasm-opt.wasm";
    let mut child = Command::new("wasm-opt")
        .args([
            "-O3",
            "--enable-bulk-memory",
            "--enable-simd",
            "--enable-mutable-globals",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-multivalue",
            "--enable-reference-types",
            src,
            "-o",
            OUT,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child.wait_with_output().ok()?;
                if status.success() {
                    return Some(());
                }
                let err = String::from_utf8_lossy(&out.stderr);
                let mut lines: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
                let keep = lines.len().saturating_sub(6);
                lines.drain(..keep);
                eprint!("wasm-opt failed ({}): ", status);
                eprintln!("{}", lines.join("\n"));
                return None;
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

fn loc() -> bool {
    loc_share();
    true
}

/// Print the line audit; return the Rust share of code lines (.rs/.js/.json).
fn loc_share() -> f64 {
    let mut buckets: BTreeMap<&'static str, usize> = BTreeMap::new();
    for root in ["crates", "web", "docs"] {
        walk(Path::new(root), &mut buckets);
    }
    let total: usize = buckets.values().sum();
    println!("fruttyfly line audit ({total} lines)");
    for (name, lines) in &buckets {
        let share = if total == 0 {
            0.0
        } else {
            *lines as f64 / total as f64 * 100.0
        };
        println!("  {name:<6} {lines:>7}  {share:5.1}%");
    }
    let code: usize = ["rs", "js", "json"]
        .iter()
        .map(|k| buckets.get(k).copied().unwrap_or(0))
        .sum();
    let rust = buckets.get("rs").copied().unwrap_or(0) as f64;
    let share = if code == 0 {
        0.0
    } else {
        rust / code as f64 * 100.0
    };
    println!("rust share of code (.rs/.js/.json): {share:.2}%");
    share
}

fn walk(dir: &Path, buckets: &mut BTreeMap<&'static str, usize>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|s| s.to_str()) == Some("target") {
                continue;
            }
            walk(&path, buckets);
        } else if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            let bucket = match ext {
                "rs" => "rs",
                "js" => "js",
                "json" => "json",
                "md" => "md",
                "html" | "css" => "web",
                "toml" => "toml",
                "wasm" => "wasm",
                _ => "other",
            };
            let lines = std::fs::read_to_string(&path)
                .map(|t| t.lines().count())
                .unwrap_or(0);
            *buckets.entry(bucket).or_default() += lines;
        }
    }
}

#[cfg(test)]
mod tests {
    /// T8 contract: cargo-deny 0.22.0 narrowed the `unmaintained` default
    /// from `all` to `workspace` and added `unsound` defaulting to
    /// `workspace`. deny.toml must pin both scopes explicitly so a tool
    /// upgrade can never silently shrink advisory visibility again.
    #[test]
    fn deny_toml_pins_advisory_scope_all() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("deny.toml");
        let raw = std::fs::read_to_string(&path).expect("deny.toml readable");
        assert!(
            raw.contains("unmaintained = \"all\""),
            "deny.toml must pin advisories.unmaintained = \"all\" explicitly"
        );
        assert!(
            raw.contains("unsound = \"all\""),
            "deny.toml must pin advisories.unsound = \"all\" explicitly"
        );
        assert!(
            raw.contains(super::CARGO_DENY_PIN),
            "deny.toml must record the cargo-deny pin {}",
            super::CARGO_DENY_PIN
        );
    }
}
