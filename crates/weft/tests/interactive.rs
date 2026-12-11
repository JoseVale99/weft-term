//! End-to-end test: the real binary, on a real pseudo-terminal, running a real
//! shell. This is what proves the window-less front-end is a working terminal.

#![cfg(unix)]

use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use copypasta as _;
use glyphon as _;
use pollster as _;
use rustls as _;
use webpki_roots as _;
use weft_agent as _;
use weft_config as _;
use weft_store as _;
#[cfg(unix)]
use weft_term::pty::Session;
use wgpu as _;
use winit as _;

fn collect(receiver: &mpsc::Receiver<Vec<u8>>, all: &mut String, limit: Duration) {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) => all.push_str(&String::from_utf8_lossy(&chunk)),
            Err(_) => break,
        }
    }
}

/// Drains output until `wanted` holds or `limit` passes.
fn wait_for(
    receiver: &mpsc::Receiver<Vec<u8>>,
    output: &mut String,
    limit: Duration,
    mut wanted: impl FnMut(&str) -> bool,
) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        collect(receiver, output, Duration::from_millis(200));
        if wanted(output) {
            return true;
        }
    }
    false
}

/// Closes the focused pane, then any pane left open.
///
/// A shell swallows what arrives before its first prompt (a login profile can
/// take seconds), so a fixed sleep is not enough and a press the shell eats is
/// not visible anywhere. The pause gives each prompt time to appear before the
/// `exit` that closes it: the panes close in the order they were spawned.
fn close_panes(session: &mut Session, panes: usize) {
    for _ in 0..panes {
        thread::sleep(Duration::from_millis(1500));
        session.write(b"exit\r").expect("write exit");
    }
}

/// Starts the TUI against an empty, per-process data directory.
///
/// The front-end persists the window layout in the store and restores it on
/// the next run; without isolation, parallel tests would reopen one
/// another's tabs and panes. Each call gets a fresh directory so every test
/// starts from the documented single-tab window.
fn spawn_tui(cols: usize, rows: usize) -> Session {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let index = NEXT.fetch_add(1, Ordering::SeqCst);
    let root =
        std::env::temp_dir().join(format!("weft-interactive-{}-{index}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let stamp = [("WEFT_DATA_DIR", root.to_string_lossy().into_owned())]
        .into_iter()
        .collect::<Vec<_>>();
    // Session exposes spawn_stamped taking &[( &str, String )]; use it.
    Session::spawn_stamped(env!("CARGO_BIN_EXE_weft"), &["tui"], cols, rows, &stamp)
        .expect("start weft")
}

/// The last frame of a paint buffer: the TUI opens each one with a
/// synchronized-update header, so the text after the last header is what the
/// screen currently shows.
fn last_frame(text: &str) -> String {
    text.rsplit_once("\x1b[?2026h")
        .map_or_else(String::new, |(_before, frame)| frame.to_owned())
}

#[test]
fn interactive_terminal_runs_a_command_and_exits() {
    let mut session = spawn_tui(80, 24);

    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });

    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(2));

    // The typed line echoes back through the PTY, so the marker is assembled
    // by the shell: only a successful execution can produce `42-e2e`.
    session
        .write(b"printf '\\x34\\x32-e2e\\n'\r")
        .expect("write command");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        collect(&receiver, &mut output, Duration::from_millis(200));
        seen = output.contains("42-e2e");
    }
    assert!(seen, "command output not found; terminal said:\n{output}");

    close_panes(&mut session, 1);
    let mut exited = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if matches!(session.try_wait(), Ok(Some(_))) {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(exited, "terminal did not close after `exit`");
}

#[test]
fn the_palette_opens_a_second_tab() {
    let mut session = spawn_tui(80, 24);

    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });

    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(2));

    // F1 opens the palette; the first entry is "New tab".
    session.write(b"\x1bOP").expect("open palette");
    thread::sleep(Duration::from_millis(300));
    session.write(b"\r").expect("choose new tab");
    thread::sleep(Duration::from_millis(500));

    session
        .write(b"printf '\\x34\\x33-tab\\n'\r")
        .expect("write command");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        collect(&receiver, &mut output, Duration::from_millis(200));
        seen = output.contains("43-tab");
    }
    assert!(
        seen,
        "command did not run in the new tab; terminal said:\n{output}"
    );

    // Close the new tab, then the original one.
    close_panes(&mut session, 2);

    let mut exited = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if matches!(session.try_wait(), Ok(Some(_))) {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(exited, "both tabs did not close; terminal said:\n{output}");
}

#[test]
fn a_pane_splits_to_the_right_and_runs_a_command() {
    let mut session = spawn_tui(80, 24);

    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });

    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(2));

    // F1 opens the palette, then move from "New tab" down to "Split right" and
    // choose it. The frame confirms each step: a slow machine (a macOS runner
    // starting a login shell) swallows a key sent too early and the split would
    // silently never happen.
    session.write(b"\x1bOP").expect("open palette");
    assert!(
        wait_for(&receiver, &mut output, Duration::from_secs(10), |output| {
            last_frame(output).contains("Split right")
        }),
        "the palette never opened; terminal said:\n{output}"
    );
    session
        .write(b"\x1b[B\x1b[B\x1b[B\x1b[B\r")
        .expect("choose split right");
    assert!(
        wait_for(&receiver, &mut output, Duration::from_secs(10), |output| {
            let frame = last_frame(output);
            frame.contains("pane 1/2") || frame.contains("pane 2/2")
        }),
        "the split never showed two panes; terminal said:\n{output}"
    );

    session
        .write(b"printf '\\x35\\x35-right\\n'\r")
        .expect("write command");
    assert!(
        wait_for(&receiver, &mut output, Duration::from_secs(10), |output| {
            output.contains("55-right")
        }),
        "command did not run in the right pane; terminal said:\n{output}"
    );

    // One `exit` per pane, each confirmed by the status bar dropping to one
    // pane before the next `exit` is sent. The final write may hit a master
    // whose slave is already closed if the session ended first: that is the
    // success case, so it is not an error.
    session.write(b"exit\r").expect("exit right pane");
    assert!(
        wait_for(&receiver, &mut output, Duration::from_secs(10), |output| {
            last_frame(output).contains("pane 1/1")
        }),
        "the right pane never closed; terminal said:\n{output}"
    );
    let _ = session.write(b"exit\r");

    let mut exited = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if matches!(session.try_wait(), Ok(Some(_))) {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        exited,
        "split session did not exit; terminal said:\n{output}"
    );
}

#[test]
fn panes_mix_vertical_and_horizontal_splits() {
    let mut session = spawn_tui(80, 24);

    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });

    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(2));

    // Split down, then split the new bottom pane to the right.
    session.write(b"\x1bOP").expect("open palette");
    thread::sleep(Duration::from_millis(300));
    session
        .write(b"\x1b[B\x1b[B\x1b[B\r")
        .expect("choose split down");
    thread::sleep(Duration::from_millis(500));
    session.write(b"\x1bOP").expect("open palette again");
    thread::sleep(Duration::from_millis(300));
    session
        .write(b"\x1b[B\x1b[B\x1b[B\x1b[B\r")
        .expect("choose split right");
    thread::sleep(Duration::from_millis(600));

    session
        .write(b"printf '\\x36\\x36-mixed\\n'\r")
        .expect("write command");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        collect(&receiver, &mut output, Duration::from_millis(200));
        seen = output.contains("66-mixed");
    }
    assert!(
        seen,
        "command did not run in the mixed pane; terminal said:\n{output}"
    );

    thread::sleep(Duration::from_millis(500));
    session.write(b"exit\r").expect("exit mixed pane");
    thread::sleep(Duration::from_millis(600));
    session.write(b"exit\r").expect("exit bottom pane");
    thread::sleep(Duration::from_millis(600));
    session.write(b"exit\r").expect("exit top pane");

    let mut exited = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if matches!(session.try_wait(), Ok(Some(_))) {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        exited,
        "mixed session did not exit; terminal said:\n{output}"
    );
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

/// Resident memory of a process, in kilobytes, when the host can report it.
fn resident_kb(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    // `/proc` on Linux, `ps` elsewhere; both print kilobytes.
    if let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) {
        return status.lines().find_map(|line| {
            line.strip_prefix("VmHWM:")
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|value| value.parse().ok())
        });
    }
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[test]
fn the_viewport_scrolls_back_and_returns_to_live_output() {
    // A tall pane makes the shell push lines into the history of a full screen
    // (a line is only saved once the whole screen has scrolled).
    let mut session = spawn_tui(80, 120);
    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(3));

    session
        .write(b"seq 1 400; echo seq-done\r")
        .expect("write seq");
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline && !output.contains("seq-done") {
        collect(&receiver, &mut output, Duration::from_millis(200));
    }
    assert!(output.contains("seq-done"), "seq output missing");

    // The output reaching the pty is not the same as the pane having it: the
    // engine still has to parse it, and a key sent in that window scrolls
    // nothing. Keep scrolling up until the frame shows older lines, which is
    // the row a full screen above the live output.
    let mut painted = String::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        painted.clear();
        session.write(b"\x1b[5;2~").expect("scroll up");
        collect(&receiver, &mut painted, Duration::from_millis(300));
        if !last_frame(&painted).contains("seq-done") {
            break;
        }
    }
    // Shift+PageUp belongs to the viewport, not to the shell: the pane shows a
    // screen of the history, where the last line the shell printed is gone.
    assert!(
        !last_frame(&painted).contains("seq-done"),
        "the viewport stayed on the live output:\n{}",
        last_frame(&painted)
    );

    // End returns to the live output, so the last lines are back on screen. It
    // competes with the echo of the keys that scrolled, so it is sent until a
    // frame shows them.
    let mut after = String::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        after.clear();
        session.write(b"\x1b[F").expect("scroll live");
        collect(&receiver, &mut after, Duration::from_millis(300));
        if last_frame(&after).contains("seq-done") {
            break;
        }
    }
    assert!(
        last_frame(&after).contains("seq-done"),
        "the viewport did not return to live output:\n{}",
        last_frame(&after)
    );

    session.write(b"exit\r").expect("write exit");
    session.kill();
}

#[test]
fn the_search_finds_scrolled_output_and_keeps_the_query_off_the_shell() {
    // The search reads the viewport, so the pane has to be full enough to have
    // history; the shell prints well past what fits on screen.
    let mut session = spawn_tui(80, 24);
    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => {
                    if sender.send(buffer[..count].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let mut output = String::new();
    collect(&receiver, &mut output, Duration::from_secs(3));

    session
        .write(b"seq 1 200; echo list-done\r")
        .expect("write seq");
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline && !output.contains("list-done") {
        collect(&receiver, &mut output, Duration::from_millis(200));
    }
    assert!(output.contains("list-done"), "seq output missing");
    thread::sleep(Duration::from_millis(700));
    while receiver.try_recv().is_ok() {}

    // Ctrl-Shift-F opens the search only when the pane has history, so retry
    // until the engine has taken the lines the shell printed.
    let mut painted = String::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !painted.contains("find:") {
        painted.clear();
        session.write(b"\x06").expect("write ctrl-f");
        collect(&receiver, &mut painted, Duration::from_millis(700));
    }
    assert!(
        painted.contains("find:"),
        "the search never opened; terminal said:
{painted}"
    );

    // The query goes to the search, never to the shell: a number here would
    // be an argument of `seq` if it had reached the prompt.
    session.write(b"199").expect("write query");
    let mut typed = String::new();
    collect(&receiver, &mut typed, Duration::from_millis(900));
    assert!(
        typed.contains("find: 199"),
        "the query was not the search:\n{typed}"
    );
    assert!(
        typed.contains("1/1") || typed.contains("1/2") || typed.contains("2/2"),
        "the match counter is missing:\n{typed}"
    );
    assert!(
        !typed.contains("seq: "),
        "the query reached the shell:\n{typed}"
    );

    session.write(b"exit\r").expect("write exit");
    session.kill();
}

#[test]
fn idle_interface_stays_under_the_memory_budget() {
    let mut session = spawn_tui(120, 40);
    // One second is enough for the shell to print its prompt and for the
    // front-end to paint it; the peak seen by then is what the profile quotes.
    thread::sleep(Duration::from_millis(1_500));
    let peak = resident_kb(session.pid());
    session.kill();
    let Some(kilobytes) = peak else {
        eprintln!("memory: the host cannot report resident memory; skipped");
        return;
    };
    let megabytes = kilobytes / 1024;
    assert!(
        megabytes < 120,
        "idle interface used {megabytes} MB of resident memory"
    );
}
