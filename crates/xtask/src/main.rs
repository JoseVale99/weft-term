//! Repository tasks: format, lint, test and the parity entry point.
//!
//! Run from the workspace root: `cargo xtask gate`. The binary shells out to
//! `cargo` instead of reimplementing it, so the same commands work locally and
//! in CI.

// The dependency rules are a test-only check; the binary never needs them.
#[cfg(test)]
mod architecture;
mod corpus;
mod release;

use std::path::PathBuf;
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
        Some("record") => record(),
        Some("deny") => deny(),
        Some("package") => package(&args[1..]),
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
  cargo xtask deny    license and supply-chain audit (needs cargo-deny)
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
    let code = deny();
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

/// Builds the portable release archive for this host and its checksums.
///
/// The archive holds the binary, the licence, the user guide and the shell
/// integration, so it unpacks and runs without a package manager. Installers
/// for each platform (AppImage, deb, dmg, msi) wrap the same binary.
fn package(arguments: &[String]) -> ExitCode {
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!("usage: cargo xtask package [--out <dir>] [--strict] [--no-build]");
        return ExitCode::SUCCESS;
    }
    // `--no-build` lets a script build a universal binary first and then wrap
    // it, instead of the package step replacing it with a host build.
    if !arguments.iter().any(|argument| argument == "--no-build") {
        println!("==> package: cargo build --release -p weft");
        if step("package", &["build", "--release", "-p", "weft"]) != ExitCode::SUCCESS {
            return ExitCode::FAILURE;
        }
    }
    let out = arguments
        .iter()
        .position(|argument| argument == "--out")
        .and_then(|index| arguments.get(index + 1))
        .map_or_else(|| workspace_root().join("dist"), PathBuf::from);
    let strict = arguments.iter().any(|argument| argument == "--strict");
    match release::build(&out, strict) {
        Ok(paths) => {
            for path in paths {
                println!("{}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("package: {error}");
            ExitCode::FAILURE
        }
    }
}

/// License and supply-chain audit.
///
/// The tool is not a workspace dependency, so a machine without `cargo-deny`
/// skips the step with a note instead of failing the gate; CI installs it and
/// therefore always runs it.
fn deny() -> ExitCode {
    println!("==> deny: cargo deny check licenses bans sources");
    match Command::new("cargo")
        .args(["deny", "check", "licenses", "bans", "sources"])
        .status()
    {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("deny: failed with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            println!("deny: skipped, cargo-deny is not available ({error})");
            ExitCode::SUCCESS
        }
    }
}

/// Re-records the PTY corpus. Only needed when a scenario is added or the
/// expected snapshot must change on purpose; recordings are reviewed like code.
fn record() -> ExitCode {
    let directory = corpus::corpus_dir(&workspace_root());
    println!("==> record: {}", directory.display());
    match corpus::record_all(&directory) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("record: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Workspace root: the first ancestor that carries a `Cargo.toml`.
fn workspace_root() -> PathBuf {
    let mut directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    while !directory.join("Cargo.toml").is_file() {
        if !directory.pop() {
            return PathBuf::from(".");
        }
    }
    directory
}

/// Behaviour suite for the terminal engine.
///
/// The recorded corpus in `crates/weft-term/tests/corpus` feeds real PTY bytes
/// through the parser, the grid and the block model. The unit suites cover what
/// a recording cannot express as bytes.
fn parity() -> ExitCode {
    println!("==> parity: weft-term behaviour tests and recorded corpus");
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
            "--test",
            "corpus",
        ],
    )
}
