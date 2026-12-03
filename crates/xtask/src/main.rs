//! Repository tasks: format, lint, test and the parity entry point.
//!
//! Run from the workspace root: `cargo xtask gate`. The binary shells out to
//! `cargo` instead of reimplementing it, so the same commands work locally and
//! in CI.

use std::process::{Command, ExitCode};
use std::time::Instant;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("gate") => gate(),
        Some("fmt") => step("fmt", &["fmt", "--all", "--check"]),
        Some("clippy") => step(
            "clippy",
            &["clippy", "--all-targets", "--", "-D", "warnings"],
        ),
        Some("test") => step("test", &["test", "--workspace"]),
        Some("parity") => parity(),
        Some("help" | "--help" | "-h") | None => {
            print_help();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("xtask: unknown task `{other}`");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "\
xtask: workspace tasks

Usage:
  cargo xtask gate    fmt + clippy + test + parity, in that order
  cargo xtask fmt     check formatting
  cargo xtask clippy  lint every target with -D warnings
  cargo xtask test    run the workspace tests
  cargo xtask parity  run the terminal behaviour suite
  cargo xtask help    this message"
    );
}

/// Runs fmt, clippy, test and parity, stopping at the first failure.
fn gate() -> ExitCode {
    let started = Instant::now();
    for (name, arguments) in [
        ("fmt", &["fmt", "--all", "--check"][..]),
        (
            "clippy",
            &["clippy", "--all-targets", "--", "-D", "warnings"][..],
        ),
        ("test", &["test", "--workspace"][..]),
    ] {
        let code = step(name, arguments);
        if code != ExitCode::SUCCESS {
            return code;
        }
    }
    let code = parity();
    if code != ExitCode::SUCCESS {
        return code;
    }
    println!("gate: ok in {:.1}s", started.elapsed().as_secs_f32());
    ExitCode::SUCCESS
}

/// Runs `cargo <arguments>` in the workspace root.
fn step(name: &str, arguments: &[&str]) -> ExitCode {
    println!("==> {name}: cargo {}", arguments.join(" "));
    let status = Command::new("cargo").args(arguments).status();
    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("{name}: failed with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{name}: could not run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Behaviour suite for the terminal engine.
///
/// The recorded PTY corpus described in `docs/PARITY.md` still has to be
/// generated; until then the executable specification is the test suite of
/// `weft-term`, which feeds real PTY bytes through the parser, the grid and the
/// block model.
fn parity() -> ExitCode {
    println!("==> parity: weft-term behaviour tests (recorded corpus pending)");
    step(
        "parity",
        &[
            "test",
            "-p",
            "weft-term",
            "--test",
            "engine",
            "--test",
            "blocks",
        ],
    )
}
