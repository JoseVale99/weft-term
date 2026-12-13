//! Exercise consecutive commands in a real Windows block shell.

// The dependency shims below must compile on every host so the unused
// crate dependencies lint stays satisfied where the tests do not run.

use copypasta as _;
use glyphon as _;
use pollster as _;
use rustls as _;
use webpki_roots as _;
use weft_agent as _;
use weft_config as _;
use weft_store as _;
use weft_term as _;
use wgpu as _;
use winit as _;

#[cfg(windows)]
mod windows_only {
    use std::io::Read;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use weft_term::Session;

    use super::*;

    #[test]
    fn block_shell_accepts_another_command_after_cmd_exits() {
        let dir = std::env::temp_dir().join(format!("weft shell {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stamp = [
            ("WEFT_DATA_DIR", dir.display().to_string()),
            ("WEFT_CONFIG", dir.join("config.toml").display().to_string()),
            ("WEFT_TEST_VALUE", "ready".into()),
        ];
        let mut session = Session::spawn_stamped_in(
            env!("CARGO_BIN_EXE_weft"),
            &["shell"],
            120,
            25,
            &stamp,
            Some(&dir),
        )
        .unwrap();
        let mut reader = session.try_clone_master().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(size) = reader.read(&mut buf) {
                if size == 0 || tx.send(buf[..size].to_vec()).is_err() {
                    break;
                }
            }
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        let wait_for = |marker: &str| {
            let mut output = String::new();
            while Instant::now() < deadline {
                if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(100)) {
                    output.push_str(&String::from_utf8_lossy(&bytes));
                    if output
                        .split_once(marker)
                        .is_some_and(|(_, rest)| rest.contains('>'))
                    {
                        return;
                    }
                }
            }
            panic!("missing prompt after {marker:?} in {output:?}");
        };
        wait_for("block shell");
        for label in ["first", "second"] {
            session
                .write(format!("echo {label}_%WEFT_TEST_VALUE%\r").as_bytes())
                .unwrap();
            wait_for(&format!("{label}_ready"));
            session.resize(100, 30).unwrap();
        }
        session.write(b"exit\r").unwrap();
        loop {
            if let Some(status) = session.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < deadline, "shell did not exit");
            thread::sleep(Duration::from_millis(30));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
