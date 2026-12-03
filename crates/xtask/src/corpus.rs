//! Recording of the PTY corpus described in `docs/PARITY.md`.
//!
//! Every scenario runs a small `sh -c` script on a real pseudo-terminal and
//! stores the exact bytes it produced, plus the snapshot the engine derived
//! from them. `cargo xtask parity` replays the bytes in CI, so the corpus is
//! the executable specification of the terminal.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use weft_term::corpus::{self, Action, Scenario};
use weft_term::pty::Session;

/// How long a recording may stay silent before it is abandoned.
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long to wait for the child to report its exit code.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// A scenario definition: what to run and at which size.
#[derive(Clone, Copy, Debug)]
pub struct Recording {
    pub name: &'static str,
    pub about: &'static str,
    /// POSIX `sh` script; the corpus is portable when it avoids host state.
    pub script: &'static str,
    pub cols: usize,
    pub rows: usize,
    pub portable: bool,
    /// Command the input editor submitted, when the scenario exercises blocks.
    pub captured: Option<&'static str>,
}

/// Every scenario the corpus records.
pub const RECORDINGS: &[Recording] = &[
    Recording {
        name: "sgr",
        about: "SGR colors, bold, underline, reverse and strike",
        script: "printf '\\033[0mplain \\033[1mbold\\033[0m \\033[4munder\\033[0m \\033[7mrev\\033[0m \\033[9mstrike\\033[0m\\n'",
        cols: 80,
        rows: 24,
        portable: true,
        captured: None,
    },
    Recording {
        name: "truecolor",
        about: "indexed and 24-bit SGR colors",
        script: "printf '\\033[31mred\\033[0m \\033[38;5;202morange\\033[0m \\033[38;2;16;32;48mtrue\\033[0m \\033[48;2;255;255;255mwhite bg\\033[0m\\n'",
        cols: 80,
        rows: 24,
        portable: true,
        captured: None,
    },
    Recording {
        name: "cjk",
        about: "double-width CJK and emoji cells",
        script: "printf '\\344\\275\\240\\345\\245\\275 \\360\\237\\230\\200 end\\n'",
        cols: 80,
        rows: 24,
        portable: true,
        captured: None,
    },
    Recording {
        name: "wrap",
        about: "a line longer than the margin wraps into the next row",
        script: "printf 'abcdefghijklmnopqrstuvwxy\\n'",
        cols: 10,
        rows: 4,
        portable: true,
        captured: None,
    },
    Recording {
        name: "scroll",
        about: "scrollback overflow keeps the newest lines on screen",
        script: "seq 1 200",
        cols: 40,
        rows: 8,
        portable: true,
        captured: None,
    },
    Recording {
        name: "alt-screen",
        about: "alternate screen is entered, painted and left",
        script: "printf '\\033[?1049h\\033[2J\\033[HALT SCREEN\\033[3;5Hhere\\033[?1049lback\\n'",
        cols: 40,
        rows: 10,
        portable: true,
        captured: None,
    },
    Recording {
        name: "blocks",
        about: "OSC 7 and OSC 133 A/B/C/D drive the block model",
        script: "printf '\\033]2;corpus title\\007\\033]7;file://host/tmp\\007\\033]133;A\\007$ \\033]133;B\\007echo hola\\033]133;C\\007hola\\r\\n\\033]133;D;0\\007'",
        cols: 80,
        rows: 24,
        portable: true,
        captured: Some("echo hola"),
    },
    Recording {
        name: "binary",
        about: "invalid UTF-8 is decoded without corrupting the grid",
        script: "printf 'ab\\377\\376\\000cd\\n'",
        cols: 40,
        rows: 4,
        portable: true,
        captured: None,
    },
];

/// Writes every scenario files into `directory`, one JSONL each.
pub fn record_all(directory: &Path) -> io::Result<()> {
    if std::env::consts::OS == "windows" {
        return Err(io::Error::other(
            "recording needs a POSIX shell; run it on Linux or macOS",
        ));
    }
    std::fs::create_dir_all(directory)?;
    let mut failures = 0;
    for recording in RECORDINGS {
        match record(recording) {
            Ok(mut scenario) => {
                scenario.expect = scenario.replay();
                let path = directory.join(format!("{}.jsonl", scenario.name));
                scenario.save(&path).map_err(io::Error::other)?;
                println!(
                    "recorded {} ({} bytes)",
                    path.display(),
                    scenario
                        .actions
                        .iter()
                        .map(|action| match action {
                            Action::Feed { data } => data.len() / 2,
                            Action::Resize { .. } | Action::SetCommand { .. } => 0,
                        })
                        .sum::<usize>()
                );
            }
            Err(error) => {
                failures += 1;
                eprintln!("{}: {error}", recording.name);
            }
        }
    }
    if failures > 0 {
        return Err(io::Error::other(format!("{failures} scenarios failed")));
    }
    Ok(())
}

fn record(recording: &Recording) -> io::Result<Scenario> {
    let mut session = Session::spawn(
        "sh",
        &["-c", recording.script],
        recording.cols,
        recording.rows,
    )?;
    let mut master = session.try_clone_master()?;
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        loop {
            match master.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if sender.send(buffer[..read].to_vec()).is_err() {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });

    let deadline = Instant::now() + TIMEOUT;
    let mut output = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(chunk) => output.extend_from_slice(&chunk),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if Instant::now() >= deadline {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let exit_deadline = Instant::now() + EXIT_GRACE;
    let mut exit_code = None;
    while Instant::now() < exit_deadline {
        match session.try_wait()? {
            Some(status) => {
                exit_code = status.code();
                break;
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
    session.kill();

    Ok(Scenario {
        weft_corpus: corpus::VERSION,
        name: recording.name.to_owned(),
        about: recording.about.to_owned(),
        command: vec![
            "sh".to_owned(),
            "-c".to_owned(),
            recording.script.to_owned(),
        ],
        output: corpus::to_hex(&output),
        exit_code,
        cols: recording.cols,
        rows: recording.rows,
        portable: recording.portable,
        actions: {
            let mut actions = vec![Action::Feed {
                data: corpus::to_hex(&output),
            }];
            if let Some(command) = recording.captured {
                actions.push(Action::SetCommand {
                    text: command.to_owned(),
                });
            }
            actions
        },
        expect: corpus::Expect::default(),
    })
}

/// Directory of the recorded corpus in the workspace rooted at `root`.
pub fn corpus_dir(root: &Path) -> PathBuf {
    root.join("crates/weft-term/tests/corpus")
}
