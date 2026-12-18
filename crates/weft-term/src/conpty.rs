//! Pseudo-console session driver (Windows).
//!
//! The session owns a pseudo console, the two pipes the host reads and writes,
//! and the attached child process. Behaviour mirrors the Unix driver: `read`
//! blocks until bytes or end of stream, `resize` relays the new size, and
//! closing the session ends the child.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;

use crate::sys::Conpty;

/// One running shell attached to a pseudo console.
pub struct Session {
    input: File,
    output: File,
    conpty: Conpty,
    // Taken when the session ends, so the handle is closed exactly once.
    process: Option<*mut core::ffi::c_void>,
}

// SAFETY: the process handle is an opaque kernel object used only through its
// own API. The session is not shared across threads by the application.
unsafe impl Send for Session {}

// Clippy sees the raw handle; the safety argument is the one above.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

fn exit_status(code: u32) -> ExitStatus {
    ExitStatus::from_raw(code)
}

impl Session {
    /// Spawns `program` with `args` attached to a new pseudo console.
    pub fn spawn(program: &str, args: &[&str], cols: usize, rows: usize) -> io::Result<Self> {
        Self::spawn_stamped(program, args, cols, rows, &[])
    }

    /// Spawns `program` on a new pseudo console and records the surrounding
    /// session.
    ///
    /// `stamp` holds `KEY=value` pairs for the shell environment, which is how
    /// the shell integration names the session without the interface having to
    /// know anything about shell syntax. Mirrors the Unix driver in `pty`.
    pub fn spawn_stamped(
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
        stamp: &[(&str, String)],
    ) -> io::Result<Self> {
        Self::spawn_stamped_in(program, args, cols, rows, stamp, None)
    }

    /// Starts the shell in a native working directory without shell syntax.
    pub fn spawn_stamped_in(
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
        stamp: &[(&str, String)],
        directory: Option<&Path>,
    ) -> io::Result<Self> {
        if program.is_empty()
            || program.contains(['\0', '"'])
            || args.iter().any(|arg| arg.contains('\0'))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid Windows executable name or argument",
            ));
        }
        let directory = directory.map(|path| {
            path.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>()
        });
        if directory
            .as_ref()
            .is_some_and(|path| path[..path.len() - 1].contains(&0))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "working directory contains NUL",
            ));
        }
        let (mut conpty, input, output) = Conpty::open(cols, rows)?;

        // A single wide command line, Windows style.
        let mut command_line: Vec<u16> = Vec::new();
        push_quoted(&mut command_line, program);
        for arg in args {
            command_line.push(b' ' as u16);
            push_quoted(&mut command_line, arg);
        }
        command_line.push(0);

        let environment = environment_block(
            std::env::vars_os().map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            }),
            stamp,
        );
        let process = conpty.spawn(&command_line, &environment, directory.as_deref())?;
        Ok(Self {
            input,
            output,
            conpty,
            process: Some(process),
        })
    }

    /// Sends bytes to the child, as typed input.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.input.write_all(bytes)?;
        self.input.flush()
    }

    /// Reads whatever the child produced. Returns `Ok(0)` on end of stream.
    pub fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.output.read(buffer)
    }

    /// Duplicates the output side so a reader thread can own it.
    pub fn try_clone_master(&self) -> io::Result<File> {
        self.output.try_clone()
    }

    /// Duplicates the input pipe independently of the blocking output reader.
    pub fn try_clone_writer(&self) -> io::Result<File> {
        self.input.try_clone()
    }

    /// Informs the child of a new terminal size.
    pub fn resize(&self, cols: usize, rows: usize) -> io::Result<()> {
        self.conpty.resize(cols, rows)
    }

    /// Non-blocking check for the child's exit status.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let Some(process) = self.process else {
            return Ok(None);
        };
        Ok(self.conpty.try_wait(process)?.map(exit_status))
    }

    /// Terminates the child shell. Safe to call more than once: the first call
    /// releases the handle and later ones do nothing.
    /// Identifier of the console client, or zero once it was reaped.
    pub fn pid(&self) -> u32 {
        self.process.map_or(0, crate::sys::Conpty::process_id)
    }

    pub fn kill(&mut self) {
        if let Some(process) = self.process.take() {
            self.conpty.kill(process);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Builds the sorted, deduplicated `KEY=value\0` environment block
/// `CreateProcessW` expects: every inherited entry plus the `stamp`
/// overrides, each pair terminated by a NUL and the block by a second one.
///
/// Windows requires the block sorted alphabetically by name and reads it
/// case-insensitively, so entries are deduplicated on the upper-cased key
/// (later entries \u2014 the stamp \u2014 win) and then sorted. Pairs whose key is
/// empty or contains `=` or a NUL, or whose value contains a NUL, are
/// dropped rather than allowed to corrupt the framing.
///
/// Kept platform-free (like `push_quoted`) so the block layout is testable
/// without a console; the tests below run on Windows alongside the session
/// test.
fn environment_block(
    inherited: impl IntoIterator<Item = (String, String)>,
    stamp: &[(&str, String)],
) -> Vec<u16> {
    fn push_pair(entries: &mut Vec<(String, String)>, key: &str, value: &str) {
        if key.is_empty() || key.contains('=') || key.contains('\0') || value.contains('\0') {
            return;
        }
        if let Some(pair) = entries
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
        {
            // Keep the newest casing and value: a stamp override replaces
            // the inherited entry instead of shadowing it.
            pair.0 = key.to_owned();
            pair.1 = value.to_owned();
        } else {
            entries.push((key.to_owned(), value.to_owned()));
        }
    }

    let mut entries: Vec<(String, String)> = Vec::new();
    for (key, value) in inherited {
        push_pair(&mut entries, &key, &value);
    }
    for (key, value) in stamp {
        push_pair(&mut entries, key, value);
    }
    entries.sort_by_cached_key(|(key, _)| key.to_ascii_uppercase());

    let mut block: Vec<u16> = Vec::new();
    for (key, value) in &entries {
        block.extend(key.encode_utf16());
        block.push(b'=' as u16);
        block.extend(value.encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}

/// Windows argument parsing halves backslashes before a quote. Escape literal
/// quotes and double trailing backslashes before closing a quoted argument.
fn push_quoted(out: &mut Vec<u16>, text: &str) {
    if !text.is_empty() && !text.contains('"') && !text.contains(char::is_whitespace) {
        out.extend(text.encode_utf16());
        return;
    }
    let mut slashes = 0;
    out.push(b'"' as u16);
    for unit in text.encode_utf16() {
        if unit == b'"' as u16 {
            out.extend(std::iter::repeat_n(b'\\' as u16, slashes + 1));
        }
        out.push(unit);
        slashes = if unit == b'\\' as u16 { slashes + 1 } else { 0 };
    }
    out.extend(std::iter::repeat_n(b'\\' as u16, slashes));
    out.push(b'"' as u16);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_arguments_preserve_quotes_empty_strings_and_trailing_slashes() {
        for (input, expected) in [
            ("", "\"\""),
            ("simple", "simple"),
            (r"C:\Mi carpeta\", r#""C:\Mi carpeta\\""#),
            (r#"Write-Output "a b""#, r#""Write-Output \"a b\"""#),
            (r#"a\"b"#, r#""a\\\"b""#),
        ] {
            let mut encoded = Vec::new();
            push_quoted(&mut encoded, input);
            assert_eq!(String::from_utf16(&encoded).unwrap(), expected);
        }
    }

    /// The console starts in the requested directory, reports output, and exits normally.
    #[test]
    fn a_session_spawns_and_reports_output() {
        let directory =
            std::env::temp_dir().join(format!("weft conpty cwd {}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        let directory = directory.canonicalize().expect("canonical directory");
        let directory =
            std::path::PathBuf::from(directory.to_string_lossy().trim_start_matches(r"\\?\"));
        let expected = directory.to_string_lossy().into_owned();
        let mut session = Session::spawn_stamped_in(
            "cmd.exe",
            &["/C", "echo conpty-ok & cd"],
            240,
            24,
            &[],
            Some(&directory),
        )
        .expect("spawn");
        // Reading is blocking, so the deadline only works if the read happens
        // on another thread: a console that never delivers output or EOF must
        // fail the test instead of hanging the run.
        let mut reader = session.try_clone_master().expect("clone");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        // Output can arrive before exit, and the final bytes can arrive after
        // exit. Observe both before releasing the process handle.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut drain = deadline;
        let mut output = Vec::new();
        let mut exit = None;
        while let Some(left) = drain.checked_duration_since(std::time::Instant::now()) {
            let slice = left.min(std::time::Duration::from_millis(100));
            if exit.is_none() {
                exit = session.try_wait().expect("try_wait");
                if exit.is_some() {
                    drain = deadline
                        .min(std::time::Instant::now() + std::time::Duration::from_millis(500));
                }
            }
            if exit.is_some() {
                let text = String::from_utf8_lossy(&output);
                if text.contains("conpty-ok") && text.contains(&expected) {
                    break;
                }
            }
            match receiver.recv_timeout(slice) {
                Ok(chunk) => output.extend_from_slice(&chunk),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    if exit.is_some() {
                        break;
                    }
                    std::thread::sleep(slice);
                }
            }
        }
        let output = String::from_utf8_lossy(&output).into_owned();
        session.kill();
        std::fs::remove_dir(&directory).expect("cleanup");
        assert!(
            output.contains(&expected),
            "working directory was {output:?}"
        );
        assert!(
            output.contains("conpty-ok"),
            "output was {output:?} (child {})",
            describe(exit)
        );
        let exit = exit.expect("cmd.exe did not exit");
        assert_eq!(exit.code(), Some(0), "cmd.exe failed");
    }

    /// Locates pwsh, preferring the Store app execution alias so the test
    /// exercises launching packaged PowerShell from an unpackaged process.
    #[cfg(windows)]
    fn pwsh_executable() -> Option<std::path::PathBuf> {
        let mut candidates = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(local)
                    .join("Microsoft")
                    .join("WindowsApps")
                    .join("pwsh.exe"),
            );
        }
        if let Some(path) = std::env::var_os("PATH") {
            candidates.extend(
                path.to_string_lossy()
                    .split(';')
                    .map(|entry| entry.trim().trim_matches('"'))
                    .filter(|entry| !entry.is_empty())
                    .map(|entry| std::path::PathBuf::from(entry).join("pwsh.exe")),
            );
        }
        for variable in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(directory) = std::env::var_os(variable) {
                candidates.push(
                    std::path::PathBuf::from(directory)
                        .join("PowerShell")
                        .join("7")
                        .join("pwsh.exe"),
                );
            }
        }
        candidates.into_iter().find(|candidate| candidate.is_file())
    }

    /// PowerShell 7 starts under the pseudo console and reports output.
    #[cfg(windows)]
    #[test]
    fn a_powershell_session_spawns_and_reports_output() {
        let Some(pwsh) = pwsh_executable() else {
            return;
        };
        let pwsh = pwsh.to_string_lossy().into_owned();
        let mut session = Session::spawn_stamped_in(
            &pwsh,
            &[
                "-NoLogo",
                "-NoProfile",
                "-Command",
                "Write-Output conpty-pwsh-ok",
            ],
            120,
            24,
            &[],
            None,
        )
        .expect("spawn pwsh");
        let mut reader = session.try_clone_master().expect("clone");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut output = Vec::new();
        let mut exit = None;
        while std::time::Instant::now() < deadline {
            if exit.is_none() {
                exit = session.try_wait().expect("try_wait");
            }
            match receiver.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(chunk) => output.extend_from_slice(&chunk),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    if exit.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            if exit.is_some() && String::from_utf8_lossy(&output).contains("conpty-pwsh-ok") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&output).into_owned();
        session.kill();
        assert!(
            text.contains("conpty-pwsh-ok"),
            "output was {text:?} (child {})",
            describe(exit)
        );
    }

    /// The block `CreateProcessW` wants: `KEY=value` pairs separated by single
    /// NULs and closed by a second one, stamp entries after the inherited
    /// ones so they win on duplicate keys.
    #[test]
    fn the_environment_block_layers_the_stamp_over_the_inherited_env() {
        let stamp = [("WEFT_SESSION", "4242-1700000000000".to_owned())];
        let block = environment_block(
            [
                ("PATH".to_owned(), "C:\\Windows".to_owned()),
                ("TERM".to_owned(), "dumb".to_owned()),
            ],
            &stamp,
        );
        let text = String::from_utf16_lossy(&block);
        assert_eq!(
            text,
            "PATH=C:\\Windows\0TERM=dumb\0WEFT_SESSION=4242-1700000000000\0\0"
        );
    }

    /// Keys or values that would corrupt the block's framing are dropped
    /// instead of being passed through.
    #[test]
    fn the_environment_block_drops_pairs_that_would_break_its_framing() {
        let stamp = [
            ("", "sin nombre".to_owned()),
            ("CON=CLAVE", "clave falsa".to_owned()),
        ];
        let block = environment_block([("BUENA".to_owned(), "si".to_owned())], &stamp);
        let text = String::from_utf16_lossy(&block);
        assert_eq!(text, "BUENA=si\0\0");
    }

    /// The block comes out sorted and without case-insensitive duplicates,
    /// with the stamp winning over the inherited entry it replaces:
    /// `CreateProcessW` requires both.
    #[test]
    fn the_environment_block_is_sorted_and_deduplicated() {
        let stamp = [("path", "C:\\stamp".to_owned())];
        let block = environment_block(
            [
                ("TERM".to_owned(), "dumb".to_owned()),
                ("Path".to_owned(), "C:\\heredado".to_owned()),
            ],
            &stamp,
        );
        let text = String::from_utf16_lossy(&block);
        assert_eq!(text, "path=C:\\stamp\0TERM=dumb\0\0");
    }

    /// Child state for failure messages, with the code in hex as the Windows
    /// documentation spells it.
    fn describe(status: Option<ExitStatus>) -> String {
        status.map_or_else(
            || "still running".to_string(),
            |status| match status.code() {
                Some(code) => format!("exit code {code:#010x}"),
                None => format!("status {status:?}"),
            },
        )
    }
}
