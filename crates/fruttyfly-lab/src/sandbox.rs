//! A tiny real coding sandbox: four bugs, five symbolic patches, real `cargo test`.
//!
//! The fly does not invent code. Its five-arm affordance policy picks patches
//! for a four-function Rust crate; four arms fix exactly one bug each and one
//! is a decoy. One bug depends on another (`area` calls `mul`), so its patch
//! only pays once the dependency is fixed - patch order matters, like real code.
//! The crate is written under `target/fly-sandbox` (its own workspace), the
//! real tests run, and the newly passing tests pay the arm. That is the honest
//! version of "learns to code" the model can support: it learns *which* patch
//! fixes which failing test, not how to write one.

use std::path::Path;

/// Arm names, in affordance order (mesh-compute .. checkpoint).
pub const ACTIONS: [&str; 5] = [
    "mesh-compute",
    "vision-feed",
    "ui-panel",
    "console-log",
    "checkpoint",
];

/// One intentionally broken function of the sandbox crate.
struct Bug {
    /// Function name (report/diff label).
    name: &'static str,
    /// Function signature (the body follows in braces).
    sig: &'static str,
    /// Body shipped while the bug is unfixed.
    broken: &'static str,
    /// Body shipped once the matching arm was applied.
    fixed: &'static str,
    /// Assertions of this function's test.
    test: &'static str,
}

const BUGS: [Bug; 4] = [
    Bug {
        name: "mul",
        sig: "pub fn mul(a: i32, b: i32) -> i32",
        broken: "a / b",
        fixed: "a * b",
        test: "assert_eq!(super::mul(2, 3), 6); assert_eq!(super::mul(-2, 4), -8);",
    },
    Bug {
        name: "area",
        sig: "pub fn area(w: i32, h: i32) -> i32",
        broken: "w + h",
        // Depends on the fixed `mul`: a real patch, not a self-contained one.
        fixed: "mul(w, h)",
        test: "assert_eq!(super::area(2, 3), 6); assert_eq!(super::area(4, 4), 16);",
    },
    Bug {
        name: "add",
        sig: "pub fn add(a: i32, b: i32) -> i32",
        broken: "a - b",
        fixed: "a + b",
        test: "assert_eq!(super::add(2, 3), 5); assert_eq!(super::add(-1, 1), 0);",
    },
    Bug {
        name: "dot",
        sig: "pub fn dot(a: &[i32], b: &[i32]) -> i32",
        // Does not compile: sum::<f32>() is an f32, the fn returns i32.
        broken: "a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>()",
        // Second dependent of the fixed `mul`: one broken bug blocks two patches.
        fixed: "a.iter().zip(b).map(|(x, y)| mul(*x, *y)).sum()",
        test: "assert_eq!(super::dot(&[2, 3], &[4, 5]), 23); assert_eq!(super::dot(&[], &[]), 0);",
    },
];

/// Arm index -> bug it fixes (four fix arms; the rest are decoys).
pub const FIX_ARMS: [(usize, usize); 4] = [(0, 2), (2, 0), (4, 1), (1, 3)];

/// Bug fixed by an arm, if any.
pub fn fix_for(action: usize) -> Option<usize> {
    FIX_ARMS
        .iter()
        .find(|(arm, _)| *arm == action)
        .map(|(_, bug)| *bug)
}

/// Arm that addresses a bug (the inverse of [`fix_for`]).
pub fn arm_for_bug(bug: usize) -> Option<usize> {
    FIX_ARMS
        .iter()
        .find(|(_, b)| *b == bug)
        .map(|(arm, _)| *arm)
}

/// Arms worth trying next: one per still-failing bug, minus the arms whose
/// patch is already applied (a repeat can only waste a round; a patch blocked
/// by a dependency becomes effective by itself once the dependency is fixed).
pub fn candidate_arms(failed_bugs: &[usize], applied: &[usize]) -> Vec<usize> {
    failed_bugs
        .iter()
        .filter_map(|b| arm_for_bug(*b))
        .filter(|a| !applied.contains(a))
        .collect()
}

/// Arms to offer when the failing tests are unknown (e.g. a compile error):
/// the unapplied ones, so the episode keeps making progress; every arm only
/// when nothing is left to apply.
pub fn fallback_arms(applied: &[usize]) -> Vec<usize> {
    let unapplied: Vec<usize> = (0..ACTIONS.len())
        .filter(|a| !applied.contains(a))
        .collect();
    if unapplied.is_empty() {
        (0..ACTIONS.len()).collect()
    } else {
        unapplied
    }
}

/// Order candidate arms by descending learned policy value (stable: ties keep
/// the incoming order, unknown arms count as 0.0). In the blind phase the
/// ε-greedy survey tries the first untried candidate, so the most promising arm
/// must come first instead of the lowest index.
pub fn order_by_value(candidates: &[usize], values: &[f32]) -> Vec<usize> {
    let mut out = candidates.to_vec();
    out.sort_by(|a, b| {
        let va = values.get(*a).copied().unwrap_or(0.0);
        let vb = values.get(*b).copied().unwrap_or(0.0);
        vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// True when the arm fixes a bug (decoys are false).
pub fn is_known_fix(action: usize) -> bool {
    fix_for(action).is_some()
}

/// Distinct bug ids fixed by the applied arm set, sorted.
pub fn fixes_in(applied: &[usize]) -> Vec<usize> {
    let mut bugs: Vec<usize> = applied.iter().filter_map(|a| fix_for(*a)).collect();
    bugs.sort_unstable();
    bugs.dedup();
    bugs
}

/// Names of the functions the applied arm set has fixed, in bug order.
pub fn fixed_functions(applied: &[usize]) -> Vec<&'static str> {
    fixes_in(applied)
        .into_iter()
        .filter_map(|b| BUGS.get(b).map(|bug| bug.name))
        .collect()
}

/// Reward of one coding round (R3): newly passing tests pay the arm; a repeat
/// or a round whose tests actually ran and gained nothing pays `-0.1`; a round
/// where the tests could not run (compile error) pays `0` - that patch is not
/// wasted, it can pay once compilation is fixed.
pub fn round_reward(passed: usize, last_passed: usize, tests_ran: bool, repeated: bool) -> f32 {
    if let Some(gained) = passed.checked_sub(last_passed) {
        if gained > 0 {
            return gained as f32;
        }
    }
    if repeated || tests_ran {
        -0.1
    } else {
        0.0
    }
}

/// The whole sandbox crate source for the applied arm set.
pub fn project_source(applied: &[usize]) -> String {
    let fixed = fixes_in(applied);
    let mut fns = String::new();
    let mut tests = String::new();
    for (i, bug) in BUGS.iter().enumerate() {
        let body = if fixed.contains(&i) {
            bug.fixed
        } else {
            bug.broken
        };
        fns.push_str(&format!("{}\n{{\n    {body}\n}}\n\n", bug.sig));
        tests.push_str(&format!(
            "    #[test]\n    fn bug_{i}_fixed() {{\n        {}\n    }}\n",
            bug.test
        ));
    }
    format!("{fns}#[cfg(test)]\nmod tests {{\n{tests}}}\n")
}

/// Write the sandbox crate for the applied arm set. `[workspace]` keeps it
/// independent of the product workspace even though it lives under `target/`.
pub fn write_project(dir: &Path, applied: &[usize]) -> std::io::Result<()> {
    let src = dir.join("src");
    std::fs::create_dir_all(&src)?;
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"fly-sandbox\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )?;
    std::fs::write(src.join("lib.rs"), project_source(applied))
}

/// Parse every `test result:` summary line (lib + doc-tests …) into the summed
/// (passed, failed). `None` when cargo printed no summary at all.
pub fn parse_test_summary(text: &str) -> Option<(usize, usize)> {
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut seen = false;
    for line in text.lines().filter(|l| l.contains("test result:")) {
        seen = true;
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for pair in tokens.windows(2) {
            let n = pair[0].parse::<usize>().ok();
            match (n, pair[1].trim_end_matches(';')) {
                (Some(n), "passed") => passed += n,
                (Some(n), "failed") => failed += n,
                _ => {}
            }
        }
    }
    seen.then_some((passed, failed))
}

/// Bug ids named by the failure lines of a cargo test run (`tests::bug_N_fixed`).
pub fn parse_failed_tests(text: &str) -> Vec<usize> {
    let mut bugs = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("tests::bug_") else {
            continue;
        };
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(b) = digits.parse::<usize>() {
            if !bugs.contains(&b) {
                bugs.push(b);
            }
        }
    }
    bugs.sort_unstable();
    bugs
}

/// Run the sandbox tests; returns (passed, failed, failed bug ids, tail).
pub fn run_tests(dir: &Path) -> Result<(usize, usize, Vec<usize>, String), String> {
    let out = std::process::Command::new("cargo")
        .args(["test", "--quiet"])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("spawn cargo: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stdout));
    let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = tail[tail.len().saturating_sub(6)..].join("\n");
    // No summary is honest only when the crate did not compile: nothing ran,
    // and the failing test names are unknown (the error-driven loop then falls
    // back to all arms).
    let Some((passed, failed)) = parse_test_summary(&text) else {
        if text.contains("error[") || text.contains("error:") {
            return Ok((0, BUGS.len(), Vec::new(), tail));
        }
        return Err(format!("no test summary in cargo output: {text}"));
    };
    let failed_bugs = parse_failed_tests(&text);
    Ok((passed, failed, failed_bugs, tail))
}

/// Unified-ish line diff (no headers): common lines are dropped, removed
/// lines are prefixed `-` and added lines `+`. An LCS table keeps unchanged
/// lines from being reported as a remove+add pair.
pub fn line_diff(before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(format!("-{}", a[i]));
            i += 1;
        } else {
            out.push(format!("+{}", b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| format!("-{l}")));
    out.extend(b[j..].iter().map(|l| format!("+{l}")));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join("fly-sandbox-tests")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn four_fix_arms_one_per_bug_and_one_decoy() {
        let mut bugs: Vec<usize> = FIX_ARMS.iter().map(|(_, b)| *b).collect();
        bugs.sort_unstable();
        bugs.dedup();
        assert_eq!(bugs.len(), BUGS.len(), "one arm per bug");
        for (arm, bug) in FIX_ARMS.iter() {
            assert_eq!(fix_for(*arm), Some(*bug), "arm pair {arm}");
            assert!(is_known_fix(*arm));
        }
        let decoys: Vec<usize> = (0..ACTIONS.len()).filter(|a| !is_known_fix(*a)).collect();
        assert_eq!(decoys.len(), 1);
    }

    #[test]
    fn project_source_grows_with_the_fix_set() {
        let none = project_source(&[]);
        for bug in &BUGS {
            assert!(none.contains(bug.broken), "broken body missing");
            assert!(!none.contains(bug.fixed), "fixed body must wait");
        }
        let all_arms: Vec<usize> = FIX_ARMS.iter().map(|(a, _)| *a).collect();
        let all = project_source(&all_arms);
        for bug in &BUGS {
            assert!(all.contains(bug.fixed));
        }
        // Decoys never change the source.
        assert_eq!(project_source(&[3]), none);
        // Repeating an applied arm is idempotent.
        assert_eq!(project_source(&[0, 0]), project_source(&[0]));
    }

    #[test]
    fn parse_test_summary_reads_real_lines() {
        let ok =
            "running 3 tests\ntest result: ok. 3 passed; 0 failed; 0 ignored; finished in 0.01s";
        assert_eq!(parse_test_summary(ok), Some((3, 0)));
        let bad = "test result: FAILED. 1 passed; 2 failed; 0 ignored; finished in 0.02s";
        assert_eq!(parse_test_summary(bad), Some((1, 2)));
        assert_eq!(parse_test_summary("no summary here"), None);
        // Sums every summary line (lib then doc-tests).
        let two = "test result: ok. 3 passed; 0 failed\ntest result: ok. 0 passed; 0 failed";
        assert_eq!(parse_test_summary(two), Some((3, 0)));
    }

    #[test]
    fn line_diff_reports_only_the_changed_lines() {
        assert_eq!(line_diff("a\nb\nc", "a\nb\nc"), "");
        assert_eq!(line_diff("a\nb\nc", "a\nB\nc"), "-b\n+B");
        // An insertion in the middle keeps the rest as context-free noise.
        assert_eq!(line_diff("a\nc", "a\nb\nc"), "+b");
        // A full rewrite is all removed then all added.
        assert_eq!(line_diff("x\ny", "p\nq"), "-x\n-y\n+p\n+q");
        // Trailing additions are kept.
        assert_eq!(line_diff("a", "a\nb"), "+b");
    }

    #[test]
    fn fully_fixed_project_passes_real_cargo_test() {
        let dir = scratch("all-fixed");
        let all_arms: Vec<usize> = FIX_ARMS.iter().map(|(a, _)| *a).collect();
        write_project(&dir, &all_arms).unwrap();
        let (passed, failed, failed_bugs, tail) = run_tests(&dir).unwrap();
        assert_eq!(failed, 0, "all fixed must be green: {tail}");
        assert_eq!(passed, BUGS.len(), "one test per bug");
        assert!(failed_bugs.is_empty());
    }

    #[test]
    fn unfixed_project_really_fails() {
        let dir = scratch("none-fixed");
        write_project(&dir, &[]).unwrap();
        let (passed, failed, failed_bugs, tail) = run_tests(&dir).unwrap();
        assert_eq!(passed, 0);
        assert_eq!(failed, BUGS.len());
        // The dot bug does not compile, so no test names are reported.
        assert!(
            failed_bugs.is_empty(),
            "compile error hides the tests: {tail}"
        );
        assert!(tail.contains("error"), "compiler error in the tail: {tail}");
    }

    #[test]
    fn fixed_functions_follow_the_applied_set() {
        assert!(fixed_functions(&[]).is_empty());
        assert_eq!(fixed_functions(&[2]), vec!["mul"]);
        assert_eq!(fixed_functions(&[4, 2]), vec!["mul", "area"]);
        assert!(fixed_functions(&[3]).is_empty(), "the decoy fixes nothing");
    }

    #[test]
    fn candidate_arms_skip_applied_and_unknown() {
        // mul = bug 0 (arm 2), area = bug 1 (arm 4), add = bug 2 (arm 0), dot = bug 3 (arm 1).
        assert_eq!(candidate_arms(&[0, 1], &[]), vec![2, 4]);
        assert_eq!(candidate_arms(&[0, 1], &[2]), vec![4]);
        assert!(candidate_arms(&[0], &[2]).is_empty(), "already applied");
        assert!(candidate_arms(&[9], &[]).is_empty(), "unknown bug");
        assert!(candidate_arms(&[], &[]).is_empty());
    }

    #[test]
    fn fallback_arms_prefer_unapplied() {
        assert_eq!(fallback_arms(&[]), vec![0, 1, 2, 3, 4]);
        assert_eq!(fallback_arms(&[0, 3]), vec![1, 2, 4]);
        assert_eq!(fallback_arms(&[0, 1, 2, 3, 4]), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn order_by_value_puts_the_best_arm_first() {
        // Learned values: arms 2 and 4 good, decoy 3 learned bad.
        let values = [0.0, -0.1, 2.0, -0.2, 1.5];
        assert_eq!(
            order_by_value(&[0, 1, 2, 3, 4], &values),
            vec![2, 4, 0, 1, 3]
        );
        // Ties keep the incoming order (stable sort).
        assert_eq!(order_by_value(&[4, 2], &[0.0; 5]), vec![4, 2]);
        // Arms without a value count as 0.0.
        assert_eq!(order_by_value(&[7, 2], &values), vec![2, 7]);
    }

    #[test]
    fn round_reward_pays_gains_and_punishes_waste() {
        assert_eq!(round_reward(1, 0, true, false), 1.0);
        assert_eq!(round_reward(3, 1, true, false), 2.0);
        assert_eq!(round_reward(1, 1, true, false), -0.1, "repeat pays nothing");
        assert_eq!(
            round_reward(0, 0, true, false),
            -0.1,
            "tested decoy pays nothing"
        );
        assert_eq!(
            round_reward(0, 2, true, false),
            -0.1,
            "never a negative gain"
        );
        assert_eq!(
            round_reward(0, 0, false, false),
            0.0,
            "a compile-error round is not wasted: the patch can pay later"
        );
        assert_eq!(
            round_reward(0, 0, false, true),
            -0.1,
            "a repeat is waste even when the tests could not run"
        );
    }

    #[test]
    fn dependent_patch_pays_only_after_its_dependency() {
        // area (arm 4) is fixed but mul (arm 2) is not: the area test still fails.
        let area_only = project_source(&[4]);
        assert!(area_only.contains("mul(w, h)"), "area patch applied");
        assert!(area_only.contains("a / b"), "mul still broken");
        let dir = scratch("dependent");
        write_project(&dir, &[4]).unwrap();
        let (passed, failed, failed_bugs, tail) = run_tests(&dir).unwrap();
        assert_eq!(passed, 0, "dependent patch must not pay yet: {tail}");
        assert_eq!(failed, BUGS.len());
        assert!(failed_bugs.is_empty(), "still a compile error");
        // dot and area are both fixed, but mul is not: both stay blocked.
        write_project(&dir, &[1, 4]).unwrap();
        let (passed, failed, _, tail) = run_tests(&dir).unwrap();
        assert_eq!(
            passed, 0,
            "two dependents of a broken mul pay nothing: {tail}"
        );
        assert_eq!(failed, BUGS.len());
        // Fix the dependency and the compile error: mul + area + dot pass now.
        write_project(&dir, &[1, 2, 4]).unwrap();
        let (passed, failed, failed_bugs, tail) = run_tests(&dir).unwrap();
        assert_eq!(passed, 3, "mul+area+dot must pass: {tail}");
        assert_eq!(failed, 1, "add is still broken: {tail}");
        assert_eq!(failed_bugs, vec![2]);
    }

    #[test]
    fn parse_failed_tests_reads_failure_lines() {
        let text = "failures:\n    tests::bug_1_fixed\n    tests::bug_2_fixed\n\ntest result: FAILED. 1 passed; 2 failed";
        assert_eq!(parse_failed_tests(text), vec![1, 2]);
        // The summary block repeats the list; duplicates collapse.
        let twice = "failures:\n    tests::bug_1_fixed\n\nfailures:\n    tests::bug_1_fixed";
        assert_eq!(parse_failed_tests(twice), vec![1]);
        assert!(parse_failed_tests("test result: ok. 3 passed; 0 failed").is_empty());
    }
}
