//! A tiny real coding sandbox: five symbolic patches, real `cargo test`.
//!
//! The fly does not write code. Its five-arm affordance policy picks one of
//! five patches for a one-function Rust crate; the crate is written under
//! `target/fly-sandbox` (its own workspace), the real tests run, and the
//! outcome pays the chosen arm. That is the honest version of "learns to
//! code" the model can support: it learns *which* patch passes, not how to
//! invent one.

use std::path::Path;

/// Arm names, in affordance order (mesh-compute .. checkpoint).
pub const ACTIONS: [&str; 5] = [
    "mesh-compute",
    "vision-feed",
    "ui-panel",
    "console-log",
    "checkpoint",
];

/// Bodies for `answer`; only index 0 is the sum the tests expect.
const BODIES: [&str; 5] = ["a + b", "a - b", "a * b", "a + b + 1", "a + b - 1"];

/// The patched function body for one arm (unknown arms get a wrong one).
pub fn action_body(action: usize) -> &'static str {
    BODIES.get(action).copied().unwrap_or(BODIES[1])
}

/// True for the only arm the sandbox tests can pass.
pub fn is_known_fix(action: usize) -> bool {
    action == 0
}

fn project_source(action: usize) -> String {
    format!(
        r#"pub fn answer(a: i32, b: i32) -> i32 {{
    {}
}}

#[cfg(test)]
mod tests {{
    #[test]
    fn answer_is_the_sum() {{
        assert_eq!(super::answer(2, 3), 5);
        assert_eq!(super::answer(-1, 1), 0);
    }}
}}
"#,
        action_body(action)
    )
}

/// Write the sandbox crate for one arm. `[workspace]` keeps it independent
/// of the product workspace even though it lives under `target/`.
pub fn write_project(dir: &Path, action: usize) -> std::io::Result<()> {
    let src = dir.join("src");
    std::fs::create_dir_all(&src)?;
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"fly-sandbox\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )?;
    std::fs::write(src.join("lib.rs"), project_source(action))
}

/// Run the sandbox tests; returns (passed, tail of cargo output).
pub fn run_tests(dir: &Path) -> Result<(bool, String), String> {
    let out = std::process::Command::new("cargo")
        .args(["test", "--quiet"])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("spawn cargo: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&out.stdout).to_string();
    }
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let keep = lines.len().saturating_sub(6);
    lines.drain(..keep);
    Ok((out.status.success(), lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_one_arm_is_the_fix() {
        assert!(is_known_fix(0));
        assert_eq!(ACTIONS.len(), BODIES.len());
        for a in 1..BODIES.len() {
            assert!(!is_known_fix(a), "arm {a}");
        }
        let mut bodies = BODIES.to_vec();
        bodies.sort();
        bodies.dedup();
        assert_eq!(bodies.len(), BODIES.len(), "bodies must differ");
    }

    #[test]
    fn project_source_embeds_the_arm() {
        for (a, body) in BODIES.iter().enumerate() {
            let src = project_source(a);
            assert!(src.contains(body), "arm {a}");
            assert!(src.contains("answer_is_the_sum"));
        }
        // Unknown arms fall back to a wrong body, never the fix.
        assert_eq!(action_body(99), BODIES[1]);
    }
}
