//! PTY session driver.
//!
//! A session owns the master side of a pseudo-terminal and the child shell. The
//! application reads bytes from the master, feeds them to the terminal and
//! writes user input back. All platform differences live in [`crate::sys`].

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::sys;

/// One running shell attached to a pseudo-terminal.
#[derive(Debug)]
pub struct Session {
    master: File,
    child: Child,
}

impl Session {
    /// Spawns `program` with `args` on a new PTY of the given size.
    pub fn spawn(program: &str, args: &[&str], cols: usize, rows: usize) -> io::Result<Self> {
        Self::spawn_stamped(program, args, cols, rows, &[])
    }

    /// Spawns `program` on a new PTY and records the surrounding session.
    ///
    /// `stamp` holds `KEY=value` pairs for the shell environment, which is how
    /// the shell integration names the session without the interface having to
    /// know anything about shell syntax.
    pub fn spawn_stamped(
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
        stamp: &[(&str, String)],
    ) -> io::Result<Self> {
        Self::spawn_stamped_in(program, args, cols, rows, stamp, None)
    }

    /// Spawns with a native working directory, before the shell reads its startup files.
    pub fn spawn_stamped_in(
        program: &str,
        args: &[&str],
        cols: usize,
        rows: usize,
        stamp: &[(&str, String)],
        directory: Option<&Path>,
    ) -> io::Result<Self> {
        let (master, slave, _path) = sys::open_pty()?;
        sys::set_size(slave.as_raw_fd(), cols, rows)?;

        let stdin = Stdio::from(slave.try_clone()?);
        let stdout = Stdio::from(slave.try_clone()?);
        let stderr = Stdio::from(slave);

        let mut command = Command::new(program);
        if let Some(directory) = directory {
            command.current_dir(directory);
        }
        command
            .args(args)
            .stdin(stdin)
            .stdout(stdout)
            .stderr(stderr)
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor");
        for (key, value) in stamp {
            command.env(key, value);
        }

        // SAFETY: `pre_exec` runs in the child between fork and exec. It only
        // calls async-signal-safe functions (`setsid`, `ioctl`) and allocates
        // nothing, which is the documented requirement.
        unsafe {
            command.pre_exec(|| {
                if sys::new_session() < 0 {
                    return Err(io::Error::last_os_error());
                }
                if sys::take_control_tty(0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let child = command.spawn()?;
        Ok(Self { master, child })
    }

    /// Sends bytes to the child, as typed input.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.master.write_all(bytes)?;
        self.master.flush()
    }

    /// Reads whatever the child produced. Returns `Ok(0)` on end of stream.
    pub fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.master.read(buffer)
    }

    /// Duplicates the master side so a reader thread can own it.
    pub fn try_clone_master(&self) -> io::Result<File> {
        self.master.try_clone()
    }

    /// Duplicates the input side for an independent, serialized writer.
    pub fn try_clone_writer(&self) -> io::Result<File> {
        self.master.try_clone()
    }

    /// Informs the child of a new terminal size.
    pub fn resize(&self, cols: usize, rows: usize) -> io::Result<()> {
        sys::set_size(self.master.as_raw_fd(), cols, rows)
    }

    /// Non-blocking check for the child's exit status.
    pub fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }

    /// Terminates the child shell.
    /// Identifier of the process running on the other side of the PTY.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Closing the master would hang the child on its next write; end it.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_starts_in_its_native_directory() {
        let directory =
            std::env::temp_dir().join(format!("weft cwd ' 日本語 {}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        let directory = directory.canonicalize().expect("canonical directory");
        let mut session =
            Session::spawn_stamped_in("/bin/sh", &["-c", "pwd"], 240, 24, &[], Some(&directory))
                .expect("spawn");
        let mut reader = session.try_clone_master().expect("reader");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut output = Vec::new();
            let _ = reader.read_to_end(&mut output);
            let _ = sender.send(output);
        });
        let output = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("output");
        session.kill();
        assert!(String::from_utf8_lossy(&output).contains(directory.to_str().expect("path")));
        std::fs::remove_dir(directory).expect("cleanup");
    }
}
