//! Shared helpers for `tests/dispatch_examples.rs`.
//!
//! Lives at `tests/support/mod.rs` (not `tests/support.rs`) so Cargo treats it
//! as a plain module rather than its own integration-test binary.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Copy, Clone, Debug)]
pub enum Expectation {
    /// Must compile and match tests/golden/<name>.json exactly.
    Passing,
    /// Not yet characterized: run it, print the normalized result, assert
    /// nothing.
    Unclassified,
}

/// One call-site's dispatch results, normalized so that volatile internal ids
/// (DefId numbers, Span ids, GenericArgs debug reprs) and machine-specific
/// absolute path prefixes (see `normalize_span_path`) don't cause
/// false-positive diffs across compiler sessions or machines/checkouts. Only
/// the human-meaningful parts are kept: the source span text and the sorted
/// set of candidate function names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DispatchSite {
    /// e.g. "src/main.rs:25:5: 25:19" for a call site local to the example
    /// itself, or "dep/src/lib.rs:36:5: 36:19" for one whose dispatch site
    /// lives in a path-dependency's own code (rustc reports spans for
    /// external crate source as absolute paths, not relative to the
    /// compiling crate's own CWD the way local spans are - normalized here
    /// the same way).
    pub span: String,
    /// true if this call site appeared under "--MAYBE EXAMPLES--" (i.e. FSA
    /// found fewer targets than CHA), false if under "--NOT EXAMPLES--".
    pub is_maybe_example: bool,
    /// Sorted, fully-qualified candidate function names per CHA.
    pub cha: Vec<String>,
    /// Sorted, fully-qualified candidate function names per FSA.
    pub fsa: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExampleRead {
    pub maybe_count: usize,
    pub not_count: usize,
    #[serde(default)]
    pub skip_calls: bool,
    pub sites: Vec<DispatchSite>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExampleResult {
    pub maybe_count: usize,
    pub not_count: usize,
    pub sites: Vec<DispatchSite>,
}

/// Parse a `stats` file (see `monomorph::logger::VOLogger::log_stats`) into a
/// normalized, comparable form.
pub fn parse_stats(text: &str) -> ExampleResult {
    let mut maybe_count = 0;
    let mut not_count = 0;
    let mut in_maybe_section = false;
    let mut sites = Vec::new();

    // Sites the analysis didn't reach (`Source: not reached ...`) get their
    // targets from CHA by construction, not from the analysis under test:
    // they're left out, along with their counts.
    let (mut skipped_maybe, mut skipped_not) = (0, 0);
    let mut lines = text.lines().peekable();
    while let Some(raw_line) = lines.next() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("Num maybe examples = ") {
            maybe_count = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("Num non-examples = ") {
            not_count = rest.trim().parse().unwrap_or(0);
        } else if line == "--MAYBE EXAMPLES--" {
            in_maybe_section = true;
        } else if line == "--NOT EXAMPLES--" {
            in_maybe_section = false;
        } else if let Some(rest) = line.strip_prefix("Span:") {
            let span = extract_quoted_field(rest, "repr: \"")
                .unwrap_or_else(|| rest.trim().to_string());
            let span = normalize_span_path(&span);
            let cha_line = lines.next().unwrap_or("");
            let fsa_line = lines.next().unwrap_or("");
            let mut unreached = false;
            while let Some(next) = lines.peek() {
                let next = next.trim();
                if next.starts_with("CHAmax") || next.starts_with("VTmax") {
                    lines.next();
                } else if let Some(source) = next.strip_prefix("Source:") {
                    unreached = source.contains("not reached");
                    lines.next();
                } else {
                    break;
                }
            }
            if unreached {
                if in_maybe_section { skipped_maybe += 1 } else { skipped_not += 1 }
                continue;
            }
            let mut cha = extract_all_quoted_fields(cha_line, "name: \"");
            let mut fsa = extract_all_quoted_fields(fsa_line, "name: \"");
            cha.sort();
            fsa.sort();
            sites.push(DispatchSite {
                span,
                is_maybe_example: in_maybe_section,
                cha,
                fsa,
            });
        }
    }

    sites.sort_by(|a, b| a.span.cmp(&b.span));
    ExampleResult {
        maybe_count: maybe_count - skipped_maybe,
        not_count: not_count - skipped_not,
        sites,
    }
}

/// Strips the machine-specific absolute path prefix up through
/// "testing_examples/" from a span's own file path, leaving only the
/// portable, relative part (e.g. "dep/src/lib.rs:36:5: 36:19" rather than
/// "/home/someone/wherever/verifopt/testing_examples/dep/src/lib.rs:36:5:
/// 36:19"). Spans for source local to the example being compiled are
/// already CWD-relative and don't need this, but rustc reports spans for
/// external/dependency crate source (e.g. a path-dependency like `dep`,
/// referenced from `dep_rewrite`) as absolute paths instead - which
/// otherwise differ across every machine/checkout (confirmed in practice:
/// a golden file blessed locally failed in CI with an otherwise-identical
/// span, differing only in this absolute prefix).
fn normalize_span_path(span: &str) -> String {
    match span.find("testing_examples/") {
        Some(idx) => span[idx + "testing_examples/".len()..].to_string(),
        None => span.to_string(),
    }
}

fn extract_quoted_field(s: &str, marker: &str) -> Option<String> {
    let idx = s.find(marker)?;
    let rest = &s[idx + marker.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_all_quoted_fields(s: &str, marker: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = s;
    while let Some(idx) = rest.find(marker) {
        rest = &rest[idx + marker.len()..];
        match rest.find('"') {
            Some(end) => {
                names.push(rest[..end].to_string());
                rest = &rest[end + 1..];
            }
            None => break,
        }
    }
    names
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn example_dir(name: &str) -> PathBuf {
    manifest_dir().join("../testing_examples").join(name)
}

/// Must match `RESULTS_DIR` and `MIR_DUMP_DIR` in monomorph/src/rewrite.rs
/// (and MIR_DUMP_DIR in the modified compiler's verifopt_rewrite.rs); the
/// harness doesn't link the monomorph library itself, only runs its binaries.
/// cargo-verifopt puts every output of a run in `<run dir>/RESULTS_DIR`.
const RESULTS_DIR: &str = "verifopt_results";
const MIR_DUMP_DIR: &str = "verifopt_mir_dumps";

/// The combined MIR dump for a run in `dir`: every per-rustc-process file in
/// `dir/verifopt_results/verifopt_mir_dumps/` (see MIR_DUMP_DIR above), concatenated in
/// sorted file-name order. cargo-verifopt sets VERIFOPT_STORE_DIR to
/// `dir/verifopt_results` for
/// every rustc it spawns, so dependencies' dumps (e.g. dep_rewrite's `dep`)
/// land here too; one file per process keeps parallel compiles from
/// interleaving, and sorting makes the concatenation deterministic.
fn read_mir_dumps(dir: &Path) -> Option<String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir.join(RESULTS_DIR).join(MIR_DUMP_DIR))
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let combined: String = files.iter().filter_map(|p| fs::read_to_string(p).ok()).collect();
    if combined.is_empty() { None } else { Some(combined) }
}

fn golden_path(name: &str) -> PathBuf {
    manifest_dir()
        .join("tests/golden")
        .join(format!("{name}.json"))
}

/// The combined MIR dump (see read_mir_dumps) is verifopt's own
/// before/after MIR dump - purely structural (locals, basic blocks,
/// statements, terminators), with no span/file-path info of its own,
/// confirmed against a real sample - so it's already portable across
/// machines/checkouts and can be compared verbatim, unlike `stats`
/// (which does need normalizing away DefId/Span/GenericArgs debug
/// reprs - see parse_stats's own doc).
fn golden_mir_path(name: &str) -> PathBuf {
    manifest_dir()
        .join("tests/golden")
        .join(format!("{name}.mir_dump.txt"))
}

/// Best-effort sysroot lookup so the child process can find `librustc_driver.so`
/// (see monomorph/README.md's Troubleshooting section) without every
/// developer having to export LD_LIBRARY_PATH by hand before running tests.
fn ld_library_path_with_sysroot() -> String {
    let sysroot = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let lib_dir = format!("{sysroot}/lib");
    match std::env::var("LD_LIBRARY_PATH") {
        Ok(existing) if !existing.is_empty() => format!("{lib_dir}:{existing}"),
        _ => lib_dir,
    }
}

struct RunOutcome {
    success: bool,
    stdout: String,
    stderr: String,
    calls_expected: Option<String>,
    calls_actual: Option<String>,
    stats: Option<String>,
    mir_dump: Option<String>,
}

fn run_verifopt(dir: &Path) -> RunOutcome {
    // `stats` is opened in append mode by VOLogger, and the MIR dumps are
    // appended to by the modified compiler, so stale files from a previous
    // run would corrupt this run's parsed output. cargo-verifopt clears the
    // dumps itself at the start of a build; clearing the whole results
    // directory here too keeps the harness independent of that.
    let _ = fs::remove_dir_all(dir.join(RESULTS_DIR));
    let _ = Command::new("cargo").arg("clean").current_dir(dir).output();

    let _ = Command::new("cargo").arg("run").current_dir(dir).output();
    let calls_expected = fs::read_to_string(dir.join("calls")).ok();

    let _ = Command::new("cargo").arg("clean").current_dir(dir).output();

    let bin = PathBuf::from(env!("CARGO_BIN_EXE_cargo-verifopt"));
    let output = Command::new(&bin)
        .arg("verifopt")
        .arg("--release")
        .current_dir(dir)
        .env("LD_LIBRARY_PATH", ld_library_path_with_sysroot())
        // The goldens test the interpreter: recorded without the RTA fallback
        // (the default since Nov 23). VERIFOPT_FALLBACK=rta (with
        // VERIFOPT_TEST_CALLS_ONLY=1) checks core-verifopt's calls.
        .env("VERIFOPT_FALLBACK", std::env::var("VERIFOPT_FALLBACK").unwrap_or_else(|_| "cha".into()))
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "failed to spawn {:?} in {:?}: {e}\n\
                 (is the pinned nightly toolchain from rust-toolchain.toml active?)",
                bin, dir
            )
        });

    let stats = fs::read_to_string(dir.join(RESULTS_DIR).join("stats")).ok();
    let mir_dump = read_mir_dumps(dir);

    let _ = Command::new(Path::new("target/release").join(dir.file_name().unwrap()))
        .current_dir(dir)
        .output();
    let calls_actual = fs::read_to_string(dir.join("calls")).ok();

    RunOutcome {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        calls_expected,
        calls_actual,
        stats,
        mir_dump,
    }
}

pub fn run_example(name: &str, expectation: Expectation) {
    let dir = example_dir(name);
    assert!(
        dir.exists(),
        "fixture directory {:?} does not exist; is testing_examples/{name} still there?",
        dir
    );

    let outcome = run_verifopt(&dir);

    match expectation {
        Expectation::Unclassified => {
            if outcome.success {
                let stats = outcome.stats.unwrap_or_default();
                let result = parse_stats(&stats);
                eprintln!(
                    "[{name}] compiled successfully; not yet checked against a golden file.\n\
                     Parsed result:\n{}\n\
                     Once you've confirmed this looks right, move this fixture to `Passing` \
                     in dispatch_examples.rs and run:\n\n    \
                     BLESS_GOLDEN=1 cargo test --test dispatch_examples -- {name}\n",
                    serde_json::to_string_pretty(&result).unwrap()
                );
            } else {
                eprintln!(
                    "[{name}] did not compile/run successfully. stderr:\n{}",
                    outcome.stderr
                );
            }
            // Intentionally no assertion: this fixture hasn't been classified yet.
        }
        Expectation::Passing => {
            assert!(
                outcome.success,
                "'{name}' is marked Passing but failed to compile/run.\nstdout:\n{}\nstderr:\n{}",
                outcome.stdout, outcome.stderr
            );

            let stats = outcome.stats.unwrap_or_else(|| {
                panic!("'{name}' ran successfully but produced no `stats` file in {dir:?}")
            });
            let actual = parse_stats(&stats);

            let golden_file = golden_path(name);
            if std::env::var("BLESS_GOLDEN").is_ok() {
                if let Some(parent) = golden_file.parent() {
                    fs::create_dir_all(parent).expect("failed to create tests/golden");
                }
                fs::write(
                    &golden_file,
                    serde_json::to_string_pretty(&actual).unwrap() + "\n",
                )
                .unwrap_or_else(|e| panic!("failed to write {:?}: {e}", golden_file));
                eprintln!("[{name}] wrote golden file {:?}", golden_file);

                let golden_mir_file = golden_mir_path(name);
                fs::write(&golden_mir_file, outcome.mir_dump.clone().unwrap_or_default())
                    .unwrap_or_else(|e| panic!("failed to write {:?}: {e}", golden_mir_file));
                eprintln!("[{name}] wrote golden mir_dump file {:?}", golden_mir_file);
                return;
            }

            let expected_text = fs::read_to_string(&golden_file).unwrap_or_else(|e| {
                panic!(
                    "'{name}' has no golden file at {:?} ({e}).\n\
                     Generate one with:\n\n    BLESS_GOLDEN=1 cargo test --test dispatch_examples -- {name}\n\n\
                     then review it before committing.",
                    golden_file
                )
            });
            let ExampleRead {
                maybe_count,
                not_count,
                skip_calls,
                sites,
            } = serde_json::from_str(&expected_text)
                .unwrap_or_else(|e| panic!("failed to parse golden file {:?}: {e}", golden_file));

            let expected = ExampleResult {
                maybe_count,
                not_count,
                sites,
            };
            // VERIFOPT_TEST_CALLS_ONLY=1: skip the golden comparisons (stats,
            // MIR) and check only that the rewritten program makes the
            // original program's calls - for trying an analysis setting the
            // goldens weren't recorded with (e.g. VERIFOPT_FALLBACK=rta).
            let calls_only = std::env::var_os("VERIFOPT_TEST_CALLS_ONLY").is_some();
            if !calls_only {
            assert_eq!(
                actual, expected,
                "'{name}' dispatch results changed. If this is an intended \
                 improvement/fix, review the diff above, then re-bless with:\n\n    \
                 BLESS_GOLDEN=1 cargo test --test dispatch_examples -- {name}"
            );

            // Confirms the rewrite itself, not just that the analysis
            // found the right dispatch site - `stats` above only shows
            // what FSA narrowed down to; this confirms the MIR that
            // narrowing actually produced matches what's expected,
            // catching regressions in the rewrite logic itself
            // (Edit::Single/Pointers/Tagged construction) that a
            // stats-only check couldn't see. Empty/absent for examples
            // that never produce a rewrite (see run_verifopt's own
            // `mir_dump` field) - that's still a meaningful, checkable
            // state, not something to skip.
            let golden_mir_file = golden_mir_path(name);
            let expected_mir = fs::read_to_string(&golden_mir_file).unwrap_or_else(|e| {
                panic!(
                    "'{name}' has no golden mir_dump file at {:?} ({e}).\n\
                     Generate one with:\n\n    BLESS_GOLDEN=1 cargo test --test dispatch_examples -- {name}\n\n\
                     then review it before committing.",
                    golden_mir_file
                )
            });
            assert_eq!(
                outcome.mir_dump.clone().unwrap_or_default(), expected_mir,
                "'{name}' rewritten MIR changed. If this is an intended \
                 improvement/fix, review the diff above, then re-bless with:\n\n    \
                 BLESS_GOLDEN=1 cargo test --test dispatch_examples -- {name}"
            );
            }

            if !skip_calls {
                assert_eq!(
                    outcome.calls_actual, outcome.calls_expected,
                    "'{name}' rewritten calls do not match the original program calls. \
                    Testing is based on direct `cargo run` evaluation, no golden files to rewrite."
                );
            }
        }
    }
}
