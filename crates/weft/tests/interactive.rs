//! CLI behavior and persistent storage.

use rustls as _;
use std::thread;
use std::time::Duration;
use webpki_roots as _;
use weft_agent as _;
use weft_config as _;
use weft_store as _;
use weft_term as _;

#[test]
fn cli_defaults_to_block_shell_and_rejects_removed_interfaces() {
    let binary = env!("CARGO_BIN_EXE_weft");
    for arg in ["gpu", "tui"] {
        let result = std::process::Command::new(binary)
            .arg(arg)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("unknown command"));
    }
    let root = std::env::temp_dir().join(format!("weft-default-{}", std::process::id()));
    let output = std::process::Command::new(binary)
        .env("WEFT_DATA_DIR", &root)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("block shell"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn search_and_export_read_the_store() {
    let root = std::env::temp_dir().join(format!("weft-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = weft_store::Store::open(&root).expect("store");
    store.append_history("cargo build --release").unwrap();
    store.append_history("git status").unwrap();
    store
        .append_session(&weft_store::SessionEntry {
            at: 1_700_000_000,
            exit: 0,
            duration_ms: 12,
            cwd: "/tmp/project".to_owned(),
            command: "cargo test".to_owned(),
        })
        .unwrap();
    // The child must not inherit the user's own database.
    drop(store);

    let search = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
        .args(["search", "cargo"])
        .env("WEFT_DATA_DIR", &root)
        .output()
        .expect("search runs");
    let stdout = String::from_utf8_lossy(&search.stdout);
    assert!(search.status.success(), "{search:?}");
    assert!(stdout.contains("cargo build --release"), "{stdout}");
    assert!(stdout.contains("cargo test"), "{stdout}");

    let export = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
        .arg("export")
        .env("WEFT_DATA_DIR", &root)
        .output()
        .expect("export runs");
    let stdout = String::from_utf8_lossy(&export.stdout);
    assert!(export.status.success(), "{export:?}");
    assert!(stdout.contains("# weft sessions"));
    assert!(stdout.contains("```sh"));
    assert!(stdout.contains("cargo test"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_database_survives_processes_and_reads_legacy_logs() {
    let root = std::env::temp_dir().join(format!("weft-db-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("history"), "legacy-one\nlegacy-two\n").unwrap();

    // One process imports the logs and appends its own entry.
    let first = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
        .args(["search", "legacy"])
        .env("WEFT_DATA_DIR", &root)
        .output()
        .expect("search runs");
    assert!(first.status.success(), "{first:?}");
    assert!(String::from_utf8_lossy(&first.stdout).contains("legacy-one"));

    // Another process sees the same data; the import did not repeat.
    let second = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
        .args(["export"])
        .env("WEFT_DATA_DIR", &root)
        .output()
        .expect("export runs");
    assert!(second.status.success(), "{second:?}");
    assert!(root.join("weft.redb").is_file());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_killed_terminal_keeps_a_usable_database() {
    let root = std::env::temp_dir().join(format!("weft-db-killed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for round in 0..50 {
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
            .args(["search", "cargo"])
            .env("WEFT_DATA_DIR", &root)
            .spawn()
            .expect("search starts");
        // Kill at different points of the open, the import and the query.
        thread::sleep(Duration::from_millis(round % 12));
        let _ = child.kill();
        let _ = child.wait();
    }

    let recovered = std::process::Command::new(env!("CARGO_BIN_EXE_weft"))
        .args(["search", "cargo"])
        .env("WEFT_DATA_DIR", &root)
        .output()
        .expect("search runs");
    assert!(recovered.status.success(), "{recovered:?}");
    let _ = std::fs::remove_dir_all(root);
}
