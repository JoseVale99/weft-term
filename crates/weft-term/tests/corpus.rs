//! Replays the recorded PTY corpus against the engine.
//!
//! Each file under `tests/corpus` is a JSONL scenario: bytes captured from a
//! real pseudo-terminal and the snapshot the engine is expected to produce.
//! A failure points at the first row, block or attribute that differs.

#[cfg(unix)]
use libc as _;
use proptest as _;
use std::fs;
use std::path::PathBuf;

use serde as _;
use serde_json as _;
use unicode_segmentation as _;

use weft_term::corpus::{self, Scenario};

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

#[test]
fn recorded_corpus_replays_identically() {
    let dir = corpus_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "the corpus is empty");

    let mut failures = Vec::new();
    for path in &paths {
        let scenario = Scenario::load(path).unwrap_or_else(|error| {
            panic!("corrupt scenario {}: {error}", path.display());
        });
        let actual = scenario.replay();
        if let Some(difference) = corpus::diff(&scenario.expect, &actual) {
            failures.push(format!(
                "{}: {}\n{difference}",
                scenario.name, scenario.about
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} recorded scenarios differ from the engine:\n\n{}",
        failures.len(),
        paths.len(),
        failures.join("\n\n")
    );
    assert!(paths.len() >= 6, "the corpus needs at least six scenarios");
}
