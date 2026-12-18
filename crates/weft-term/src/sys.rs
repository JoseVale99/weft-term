//! Thin platform layer: PTY creation, window size and terminal raw mode.
//!
//! These are the only `unsafe` calls in the engine. Every declaration mirrors
//! the C signature of the platform; callers get a safe, small API. Constants and
//! `termios` layouts differ per operating system, so each one is defined next to
//! its target instead of being imported from a C library wrapper.

#[cfg(unix)]
use std::fs::File;
#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::os::fd::{FromRawFd, RawFd};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(unix)]
use std::path::Path;

#[cfg(target_os = "linux")]
mod platform {
    pub const TIOCSCTTY: u64 = 0x540e;
    pub const TIOCGWINSZ: u64 = 0x5413;
    pub const TIOCSWINSZ: u64 = 0x5414;
    pub const TCSANOW: i32 = 0;
}

#[cfg(target_os = "macos")]
mod platform {
    pub const TIOCGWINSZ: u64 = 0x4008_7468;
    pub const TIOCSWINSZ: u64 = 0x8008_7467;
    pub const TCSANOW: i32 = 0;
}

/// `termios` as the C library lays it out on Linux (glibc/musl, x86_64/aarch64).
#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct Termios {
    c_iflag: u32,
    c_oflag: u32,
    c_cflag: u32,
    c_lflag: u32,
    c_line: u8,
    c_cc: [u8; 32],
    c_ispeed: u32,
    c_ospeed: u32,
}

/// `termios` on macOS: `tcflag_t` and `speed_t` are `unsigned long`.
#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct Termios {
    c_iflag: u64,
    c_oflag: u64,
    c_cflag: u64,
    c_lflag: u64,
    c_cc: [u8; 20],
    c_ispeed: u64,
    c_ospeed: u64,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinSize {
    rows: u16,
    cols: u16,
    xpixel: u16,
    ypixel: u16,
}

#[cfg(unix)]
unsafe extern "C" {
    fn posix_openpt(flags: i32) -> i32;
    fn grantpt(fd: i32) -> i32;
    fn unlockpt(fd: i32) -> i32;
    fn ptsname(fd: i32) -> *mut std::ffi::c_char;
    fn tcgetattr(fd: i32, termios: *mut Termios) -> i32;
    fn tcsetattr(fd: i32, action: i32, termios: *const Termios) -> i32;
    fn cfmakeraw(termios: *mut Termios);
    fn ioctl(fd: i32, request: u64, ...) -> i32;
    #[cfg(not(target_os = "macos"))]
    fn setsid() -> i32;
    fn getsid(pid: i32) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn isatty(fd: i32) -> i32;
}

#[cfg(unix)]
const O_RDWR: i32 = 2;

/// Spawn flags for `posix_spawn` on macOS: create a new session. xnu defines
/// `POSIX_SPAWN_SETSID` as 0x0400; libc 0.2 does not export it for darwin.
#[cfg(target_os = "macos")]
const POSIX_SPAWN_SETSID: i16 = 0x0400;

// SAFETY: declaration mirrors the C signature; calls pass owned descriptors
// and pointer-free commands.
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
}

/// Marks `fd` close-on-exec so the child never inherits the PTY master.
#[cfg(target_os = "macos")]
fn set_cloexec(fd: i32) {
    const F_SETFD: i32 = 2;
    const FD_CLOEXEC: i32 = 1;
    // SAFETY: fcntl on a descriptor we own, with a pointer-free command.
    unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) };
}

/// Opens a pseudo-terminal pair. Returns `(master, slave, slave_path)`.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn open_pty() -> io::Result<(File, File, String)> {
    // SAFETY: `posix_openpt` returns a new file descriptor or -1.
    let fd = unsafe { posix_openpt(O_RDWR | libc::O_NOCTTY) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor is valid and owned by us from here on.
    let master = unsafe { File::from_raw_fd(fd) };

    // SAFETY: plain ioctl-style calls on a descriptor we own.
    if unsafe { grantpt(fd) } != 0 || unsafe { unlockpt(fd) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `ptsname` returns a pointer to a static string for this fd.
    let name = unsafe { ptsname(fd) };
    if name.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the pointer is NUL-terminated and valid for the call.
    let path = unsafe { std::ffi::CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();
    // A desktop launcher can make us a session leader. Only the shell
    // should acquire this terminal, otherwise hangup terminates the host.
    let slave = std::fs::OpenOptions::new()
        .custom_flags(libc::O_NOCTTY)
        .read(true)
        .write(true)
        .open(&path)?;
    Ok((master, slave, path))
}

/// The child process of a PTY session.
///
/// On other Unix systems the standard `Command` with a `pre_exec` hook is
/// used: std picks `posix_spawn` there and the hook installs the new session
/// and controlling terminal. On macOS any `pre_exec` hook forces the slow
/// `fork`+`exec` path, whose `libSystem_atfork` handlers stall or deadlock
/// in multithreaded processes (rust-lang/rust#14232); there the child is
/// spawned with `posix_spawn` and `POSIX_SPAWN_SETSID` instead. As a BSD
/// session leader that opens the PTY slave first, the slave becomes its
/// controlling terminal automatically.
#[cfg(unix)]
#[derive(Debug)]
pub struct PtyChild {
    pid: u32,
    #[cfg(not(target_os = "macos"))]
    child: std::process::Child,
}

#[cfg(unix)]
impl PtyChild {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        #[cfg(not(target_os = "macos"))]
        return self.child.try_wait();
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::process::ExitStatusExt;
            let mut status: libc::c_int = 0;
            // SAFETY: waitpid on a process id returned by posix_spawn.
            let wait =
                unsafe { libc::waitpid(self.pid as libc::pid_t, &mut status, libc::WNOHANG) };
            if wait < 0 {
                return Err(io::Error::last_os_error());
            }
            if wait == 0 {
                return Ok(None);
            }
            Ok(Some(std::process::ExitStatus::from_raw(status)))
        }
    }

    /// Signals the child and reaps it.
    pub fn kill(&mut self) -> io::Result<()> {
        #[cfg(not(target_os = "macos"))]
        {
            self.child.kill()?;
            self.child.wait()?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            const SIGKILL: i32 = 9;
            // SAFETY: signal a process id returned by posix_spawn.
            if unsafe { libc::kill(self.pid as libc::pid_t, SIGKILL) } < 0 {
                return Err(io::Error::last_os_error());
            }
            loop {
                let mut status: libc::c_int = 0;
                // SAFETY: waitpid on a process id returned by posix_spawn.
                let wait = unsafe { libc::waitpid(self.pid as libc::pid_t, &mut status, 0) };
                if wait < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(error);
                }
                return Ok(());
            }
        }
    }
}

/// Spawns `program` with `args` as the session leader of the PTY pair whose
/// slave is open behind `slave` (and reachable at `slave_path`). `stamp` adds
/// environment variables on top of the inherited environment.
#[cfg(unix)]
pub fn spawn_pty_child(
    program: &str,
    args: &[&str],
    slave: &File,
    slave_path: &str,
    stamp: &[(&str, String)],
    directory: Option<&Path>,
) -> io::Result<PtyChild> {
    #[cfg(not(target_os = "macos"))]
    {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        // The slave path matters only on macOS, where the child opens it to
        // claim the controlling terminal.
        let _ = slave_path;
        let stdin = Stdio::from(slave.try_clone()?);
        let stdout = Stdio::from(slave.try_clone()?);
        let stderr = Stdio::from(slave.try_clone()?);

        let mut command = Command::new(program);
        // Do not force the desktop renderer on programs running in the PTY.
        if std::env::var_os("WEFT_AUTO_GL").is_some() {
            command
                .env_remove("WEFT_AUTO_GL")
                .env_remove("WGPU_BACKEND");
        }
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
                if new_session() < 0 {
                    return Err(io::Error::last_os_error());
                }
                if take_control_tty(0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let child = command.spawn()?;
        Ok(PtyChild {
            pid: child.id(),
            child,
        })
    }

    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        // The slave descriptor is only needed by the caller (size and drop);
        // this path reaches the slave through its path instead.
        let _ = slave;

        let program_c = CString::new(program)?;
        let mut argv: Vec<CString> = Vec::with_capacity(args.len() + 2);
        argv.push(program_c.clone());
        for argument in args {
            argv.push(CString::new(*argument)?);
        }
        let mut argv_ptrs: Vec<*mut libc::c_char> = argv
            .iter()
            .map(|value| value.as_ptr() as *mut libc::c_char)
            .collect();
        argv_ptrs.push(std::ptr::null_mut());

        let mut environment: Vec<(CString, CString)> = std::env::vars_os()
            .filter_map(|(key, value)| {
                Some((
                    CString::new(key.as_bytes()).ok()?,
                    CString::new(value.as_bytes()).ok()?,
                ))
            })
            .collect();
        let mut overrides: Vec<(&str, String)> = vec![
            ("TERM", "xterm-256color".to_owned()),
            ("COLORTERM", "truecolor".to_owned()),
        ];
        overrides.extend(stamp.iter().map(|(key, value)| (*key, value.clone())));
        for (key, value) in overrides {
            let key = CString::new(key)?;
            environment.retain(|(name, _)| name.as_bytes() != key.as_bytes());
            environment.push((key, CString::new(value)?));
        }
        let env_strings: Vec<CString> = environment
            .iter()
            .map(|(key, value)| {
                let mut joined = key.as_bytes().to_vec();
                joined.push(b'=');
                joined.extend_from_slice(value.as_bytes());
                CString::new(joined)
            })
            .collect::<Result<_, _>>()?;
        let mut envp: Vec<*mut libc::c_char> = env_strings
            .iter()
            .map(|value| value.as_ptr() as *mut libc::c_char)
            .collect();
        envp.push(std::ptr::null_mut());

        let slave_c = CString::new(slave_path)?;
        let directory_c = directory
            .map(|path| CString::new(path.as_os_str().as_bytes()))
            .transpose()?;

        let mut actions: libc::posix_spawn_file_actions_t = std::ptr::null_mut();
        if unsafe { libc::posix_spawn_file_actions_init(&mut actions) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut attr: libc::posix_spawnattr_t = std::ptr::null_mut();
        if unsafe { libc::posix_spawnattr_init(&mut attr) } != 0 {
            unsafe { libc::posix_spawn_file_actions_destroy(&mut actions) };
            return Err(io::Error::last_os_error());
        }

        let spawned = spawn_macos_child(
            &mut actions,
            &mut attr,
            &program_c,
            &argv_ptrs,
            &envp,
            &slave_c,
            directory_c.as_deref(),
        );
        // SAFETY: destroy calls free what init allocated; the handles stay
        // valid until they return.
        unsafe {
            libc::posix_spawnattr_destroy(&mut attr);
            libc::posix_spawn_file_actions_destroy(&mut actions);
        }
        spawned
    }
}

/// Builds the file actions and spawns with `posix_spawn` on macOS.
#[cfg(target_os = "macos")]
fn spawn_macos_child(
    actions: &mut libc::posix_spawn_file_actions_t,
    attr: &mut libc::posix_spawnattr_t,
    program: &std::ffi::CString,
    argv: &[*mut libc::c_char],
    envp: &[*mut libc::c_char],
    slave_path: &std::ffi::CString,
    directory: Option<&std::ffi::CStr>,
) -> io::Result<PtyChild> {
    if let Some(directory) = directory {
        // SAFETY: the path outlives the call; the actions own their copy.
        if unsafe { libc::posix_spawn_file_actions_addchdir_np(actions, directory.as_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    for fd in [0, 1, 2] {
        // SAFETY: the slave path outlives the call; opening it as a session
        // leader with no controlling terminal claims it as such.
        if unsafe {
            libc::posix_spawn_file_actions_addopen(actions, fd, slave_path.as_ptr(), O_RDWR, 0o600)
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    // SAFETY: attribute writes on an initialized, owned handle.
    if unsafe { libc::posix_spawnattr_setflags(attr, POSIX_SPAWN_SETSID) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut pid: libc::pid_t = 0;
    // SAFETY: every string pointer stays alive through the call, and the
    // spawned child replaces itself with the shell immediately. `posix_spawnp`
    // keeps the PATH lookup the standard `Command` would do.
    let spawned = unsafe {
        libc::posix_spawnp(
            &mut pid,
            program.as_ptr(),
            actions,
            attr,
            argv.as_ptr(),
            envp.as_ptr(),
        )
    };
    if spawned != 0 {
        // posix_spawn functions report the error number in the return value
        // and leave errno untouched.
        return Err(io::Error::from_raw_os_error(spawned));
    }
    Ok(PtyChild { pid: pid as u32 })
}

/// Opens a pseudo-terminal pair. Returns `(master, slave, slave_path)`.
///
/// The master descriptor is close-on-exec: on macOS the child is spawned with
/// `posix_spawn`, which inherits descriptors that lack the flag.
#[cfg(target_os = "macos")]
pub fn open_pty() -> io::Result<(File, File, String)> {
    // SAFETY: `posix_openpt` returns a new file descriptor or -1.
    let fd = unsafe { posix_openpt(O_RDWR | libc::O_NOCTTY) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    set_cloexec(fd);
    // SAFETY: the descriptor is valid and owned by us from here on.
    let master = unsafe { File::from_raw_fd(fd) };

    // SAFETY: plain ioctl-style calls on a descriptor we own.
    if unsafe { grantpt(fd) } != 0 || unsafe { unlockpt(fd) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `ptsname` returns a pointer to a static string for this fd.
    let name = unsafe { ptsname(fd) };
    if name.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the pointer is NUL-terminated and valid for the call.
    let path = unsafe { std::ffi::CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();
    // A desktop launcher can make us a session leader. Only the shell
    // should acquire this terminal, otherwise hangup terminates the host.
    let slave = std::fs::OpenOptions::new()
        .custom_flags(libc::O_NOCTTY)
        .read(true)
        .write(true)
        .open(&path)?;
    Ok((master, slave, path))
}

/// Size of the terminal behind `fd`, in `(columns, rows)`.
#[cfg(unix)]
pub fn window_size(fd: RawFd) -> io::Result<(usize, usize)> {
    let mut size = WinSize::default();
    // SAFETY: `TIOCGWINSZ` writes a `struct winsize` into the passed pointer.
    let result = unsafe { ioctl(fd, platform::TIOCGWINSZ, std::ptr::addr_of_mut!(size)) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    if size.cols == 0 || size.rows == 0 {
        return Err(io::Error::other("terminal reported a zero size"));
    }
    Ok((usize::from(size.cols), usize::from(size.rows)))
}

/// Resizes the terminal behind `fd`.
#[cfg(unix)]
pub fn set_size(fd: RawFd, cols: usize, rows: usize) -> io::Result<()> {
    let size = WinSize {
        rows: rows.min(usize::from(u16::MAX)) as u16,
        cols: cols.min(usize::from(u16::MAX)) as u16,
        xpixel: 0,
        ypixel: 0,
    };
    // SAFETY: `TIOCSWINSZ` reads a `struct winsize` from the passed pointer.
    let result = unsafe { ioctl(fd, platform::TIOCSWINSZ, std::ptr::addr_of!(size)) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Whether `fd` refers to a terminal.
#[cfg(unix)]
pub fn is_tty(fd: RawFd) -> bool {
    // SAFETY: `isatty` only inspects the descriptor.
    unsafe { isatty(fd) != 0 }
}

/// Starts a new session. Used in the child before `exec`.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn new_session() -> i32 {
    // SAFETY: no memory is involved; the call only changes process attributes.
    unsafe { setsid() }
}

/// Stops processes in the PTY session, including the shell's separate job groups.
#[cfg(unix)]
pub fn kill_terminal_session(leader: u32) {
    let Ok(sid) = i32::try_from(leader) else {
        return;
    };
    let Ok(processes) = std::process::Command::new("/bin/ps")
        .args(["-A", "-o", "pid="])
        .output()
    else {
        return;
    };
    const SIGKILL: i32 = 9;
    for pid in String::from_utf8_lossy(&processes.stdout)
        .split_whitespace()
        .filter_map(|value| value.parse::<i32>().ok())
    {
        // SAFETY: queries and signals take positive process identifiers. Check
        // membership before signalling to avoid touching other sessions.
        if pid > 0 && pid != sid && unsafe { getsid(pid) } == sid {
            unsafe { kill(pid, SIGKILL) };
        }
    }
}

/// Makes the terminal behind `fd` the controlling terminal of the session.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn take_control_tty(fd: RawFd) -> i32 {
    // SAFETY: `TIOCSCTTY` takes an int argument; zero means "this terminal".
    unsafe { ioctl(fd, platform::TIOCSCTTY, 0i32) }
}

// ------------------------------------------------------------------ windows
// Raw mode and screen size through the console API. The pseudo-terminal
// creation lives in `crate::pty`; here we only prepare the host terminal.

#[cfg(windows)]
mod windows_glue {
    use std::io;

    pub type StdHandle = *mut core::ffi::c_void;

    pub const STD_INPUT_HANDLE: u32 = u32::MAX - 10;
    pub const STD_OUTPUT_HANDLE: u32 = u32::MAX - 11;

    // Console mode flags we clear for raw input.
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    // Flag we set for ANSI output.
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Coord {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }

    #[repr(C)]
    struct ConsoleScreenBufferInfo {
        size: Coord,
        cursor: Coord,
        attributes: u16,
        window: SmallRect,
        maximum_window: Coord,
    }

    unsafe extern "system" {
        fn GetStdHandle(kind: u32) -> StdHandle;
        fn GetConsoleMode(handle: StdHandle, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: StdHandle, mode: u32) -> i32;
        fn GetConsoleScreenBufferInfo(handle: StdHandle, info: *mut ConsoleScreenBufferInfo)
        -> i32;
    }

    pub fn std_handle(kind: u32) -> io::Result<StdHandle> {
        // SAFETY: plain handle lookup; an invalid console returns NULL.
        let handle = unsafe { GetStdHandle(kind) };
        if handle.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "console handle is not available",
            ));
        }
        Ok(handle)
    }

    /// Size of the console output buffer, in `(columns, rows)`.
    pub fn window_size() -> io::Result<(usize, usize)> {
        let handle = std_handle(STD_OUTPUT_HANDLE)?;
        let mut info = ConsoleScreenBufferInfo {
            size: Coord::default(),
            cursor: Coord::default(),
            attributes: 0,
            window: SmallRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            maximum_window: Coord::default(),
        };
        // SAFETY: `info` is a caller-owned struct of the expected layout.
        if unsafe { GetConsoleScreenBufferInfo(handle, &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let cols = info.size.x.max(1);
        let rows = info.size.y.max(1);
        Ok((
            usize::try_from(cols).unwrap_or(1),
            usize::try_from(rows).unwrap_or(1),
        ))
    }

    /// Puts the console into raw input mode and enables VT output. The
    /// previous modes are restored on drop through `original_input` and
    /// `original_output`.
    #[derive(Debug)]
    pub struct RawModes {
        input: StdHandle,
        output: StdHandle,
        original_input: u32,
        original_output: u32,
    }

    impl RawModes {
        pub fn enable() -> io::Result<Self> {
            let input = std_handle(STD_INPUT_HANDLE)?;
            let output = std_handle(STD_OUTPUT_HANDLE)?;
            let mut original_input = 0u32;
            let mut original_output = 0u32;
            // SAFETY: caller-owned console modes.
            if unsafe { GetConsoleMode(input, &mut original_input) } == 0 {
                return Err(io::Error::last_os_error());
            }
            if unsafe { GetConsoleMode(output, &mut original_output) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let raw_input =
                original_input & !(ENABLE_PROCESSED_INPUT | ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT);
            let vt_output = original_output | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
            if unsafe { SetConsoleMode(input, raw_input) } == 0
                || unsafe { SetConsoleMode(output, vt_output) } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                input,
                output,
                original_input,
                original_output,
            })
        }
    }

    impl Drop for RawModes {
        fn drop(&mut self) {
            // SAFETY: restores the modes saved by `enable`.
            unsafe {
                SetConsoleMode(self.input, self.original_input);
                SetConsoleMode(self.output, self.original_output);
            }
        }
    }

    // -- pseudo console -----------------------------------------------------

    // The aliases keep the names the Windows API documents; renaming them
    // would only distance the code from its source of truth.
    #[allow(clippy::upper_case_acronyms)]
    pub type HRESULT = i32;
    pub type Bool = i32;

    pub const S_OK: HRESULT = 0;
    pub const WAIT_OBJECT_0: u32 = 0;
    pub const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
    const ERROR_ACCESS_DENIED: i32 = 5;
    pub const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
    /// Marks the environment block passed to `CreateProcessW` as UTF-16.
    /// Without it the block is read as ANSI and a wide block is rejected
    /// with `ERROR_INVALID_PARAMETER`.
    pub const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    /// Set when `StartupInfoW::std_*` carry the child's standard handles.
    pub const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
    /// The handle value Windows documents as "no handle".
    pub const INVALID_HANDLE_VALUE: StdHandle = -1isize as StdHandle;
    pub const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x0002_0016;
    const PROC_THREAD_ATTRIBUTE_JOB_LIST: usize = 0x0002_000D;
    pub const INFINITE: u32 = 0xFFFF_FFFF;

    #[allow(clippy::upper_case_acronyms)]
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct HPCON(*mut core::ffi::c_void);

    #[repr(C)]
    struct StartupInfoW {
        size: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_count_chars: u32,
        y_count_chars: u32,
        fill_attribute: u32,
        flags: u32,
        show_window: u16,
        reserved2: u16,
        reserved3: *mut u8,
        std_input: StdHandle,
        std_output: StdHandle,
        std_error: StdHandle,
    }

    #[repr(C)]
    struct StartupInfoExW {
        info: StartupInfoW,
        attribute_list: *mut core::ffi::c_void,
    }

    #[repr(C)]
    struct ProcessInformation {
        process: StdHandle,
        thread: StdHandle,
        process_id: u32,
        thread_id: u32,
    }

    unsafe extern "system" {
        fn CreatePipe(
            read: *mut StdHandle,
            write: *mut StdHandle,
            attributes: *const core::ffi::c_void,
            size: u32,
        ) -> Bool;
        fn CreatePseudoConsole(
            size: Coord,
            input: StdHandle,
            output: StdHandle,
            flags: u32,
            hpc: *mut HPCON,
        ) -> HRESULT;
        fn ResizePseudoConsole(hpc: HPCON, size: Coord) -> HRESULT;
        fn ClosePseudoConsole(hpc: HPCON);
        fn InitializeProcThreadAttributeList(
            list: *mut core::ffi::c_void,
            count: u32,
            flags: u32,
            size: *mut usize,
        ) -> Bool;
        fn DeleteProcThreadAttributeList(list: *mut core::ffi::c_void);
        fn UpdateProcThreadAttribute(
            list: *mut core::ffi::c_void,
            flags: u32,
            attribute: usize,
            value: *mut core::ffi::c_void,
            value_size: usize,
            previous: *mut core::ffi::c_void,
            ret: *mut *mut core::ffi::c_void,
        ) -> Bool;
        fn CreateProcessW(
            application: *const u16,
            command_line: *mut u16,
            process_attributes: *const core::ffi::c_void,
            thread_attributes: *const core::ffi::c_void,
            inherit: Bool,
            flags: u32,
            environment: *const core::ffi::c_void,
            current_directory: *const u16,
            startup: *const StartupInfoW,
            information: *mut ProcessInformation,
        ) -> Bool;
        fn WaitForSingleObject(handle: StdHandle, milliseconds: u32) -> u32;
        fn GetExitCodeProcess(handle: StdHandle, code: *mut u32) -> Bool;
        fn GetProcessId(process: StdHandle) -> u32;
        fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> StdHandle;
        fn TerminateJobObject(job: StdHandle, code: u32) -> Bool;
        fn TerminateProcess(handle: StdHandle, code: u32) -> Bool;
        fn CloseHandle(handle: StdHandle) -> Bool;
    }

    /// An open pseudo console. Closes itself on drop.
    pub struct Conpty {
        hpc: HPCON,
        job: Option<std::os::windows::io::OwnedHandle>,
        // The console-side ends. They are released once a client is attached,
        // as the documentation requires, so they are owned here until then.
        input_read: StdHandle,
        output_write: StdHandle,
    }

    impl std::fmt::Debug for Conpty {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Conpty").finish_non_exhaustive()
        }
    }

    // SAFETY: the raw pseudo-console handle is an opaque kernel object; we only
    // ever pass it back to its own API. `Conpty` is used from the main thread
    // and its handles are not shared.
    unsafe impl Send for Conpty {}

    /// Owns the backing storage for an initialized process attribute list.
    struct ProcThreadAttributes {
        storage: Vec<usize>,
        job_handles: Vec<StdHandle>,
    }

    impl ProcThreadAttributes {
        fn new(hpc: HPCON, job: Option<&std::os::windows::io::OwnedHandle>) -> io::Result<Self> {
            use std::os::windows::io::AsRawHandle;

            let job_handles = match job {
                Some(job) => vec![job.as_raw_handle()],
                None => Vec::new(),
            };
            let count = if job_handles.len() == 1 { 2 } else { 1 };
            let mut list_size = 0usize;
            // SAFETY: a NULL list only asks for the required size.
            let measured = unsafe {
                InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &mut list_size)
            };
            if measured == 0 {
                // The documented answer to the measuring call is exactly
                // ERROR_INSUFFICIENT_BUFFER, with the size already written.
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER) {
                    return Err(error);
                }
            }
            if list_size == 0 {
                return Err(io::Error::other(
                    "InitializeProcThreadAttributeList reported no size",
                ));
            }
            // The attribute list is a chain of pointer-sized nodes, so its
            // backing store is aligned like one instead of like bytes.
            let mut storage = vec![0usize; list_size.div_ceil(std::mem::size_of::<usize>())];
            let list = storage.as_mut_ptr().cast::<core::ffi::c_void>();
            // SAFETY: the buffer is sized and aligned for all attributes.
            if unsafe { InitializeProcThreadAttributeList(list, count, 0, &mut list_size) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut attributes = Self {
                storage,
                job_handles,
            };
            let list = attributes.storage.as_mut_ptr().cast::<core::ffi::c_void>();
            // SAFETY: this attribute takes the pseudo-console handle itself as
            // the value, not a pointer to it. Passing the address of a local
            // hands the child an invalid handle, and it dies in its loader with
            // STATUS_DLL_INIT_FAILED (0xc0000142) before running anything.
            if unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                    hpc.0,
                    std::mem::size_of::<HPCON>(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if !attributes.job_handles.is_empty() {
                let job_size = std::mem::size_of_val(attributes.job_handles.as_slice());
                let job_values = attributes.job_handles.as_mut_ptr().cast();
                // SAFETY: the list is initialized and the job-handle array stays
                // alive until CreateProcessW. The child joins before it can spawn.
                if unsafe {
                    UpdateProcThreadAttribute(
                        list,
                        0,
                        PROC_THREAD_ATTRIBUTE_JOB_LIST,
                        job_values,
                        job_size,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(attributes)
        }

        fn as_mut_ptr(&mut self) -> *mut core::ffi::c_void {
            self.storage.as_mut_ptr().cast()
        }
    }

    impl Drop for ProcThreadAttributes {
        fn drop(&mut self) {
            // SAFETY: the list was initialized by `new`.
            unsafe {
                DeleteProcThreadAttributeList(
                    self.storage.as_mut_ptr().cast::<core::ffi::c_void>(),
                );
            }
        }
    }

    impl Conpty {
        /// Identifier of the process attached to this console.
        // The handle is an opaque kernel object that only its own API
        // touches; `not_unsafe_ptr_arg_deref` cannot see the SAFETY contract
        // documented above each call.
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub fn process_id(process: StdHandle) -> u32 {
            // SAFETY: the handle was returned by `CreateProcessW` and stays
            // valid until the session closes it.
            unsafe { GetProcessId(process) }
        }

        /// Creates a pseudo console of `cols` by `rows` wired to a fresh pipe
        /// pair. Returns the console plus the pipes the host keeps: the input
        /// write end and the output read end.
        pub fn open(cols: usize, rows: usize) -> io::Result<(Self, std::fs::File, std::fs::File)> {
            let (input_read, input_write) = open_pipe()?;
            let (output_read, output_write) = open_pipe()?;
            let size = Coord {
                x: i16::try_from(cols).unwrap_or(i16::MAX),
                y: i16::try_from(rows).unwrap_or(i16::MAX),
            };
            let mut hpc = HPCON::default();
            // SAFETY: all handles were just created and are valid; the struct
            // receives the new handle.
            let status =
                unsafe { CreatePseudoConsole(size, input_read, output_write, 0, &mut hpc) };
            if status != S_OK {
                return Err(io::Error::other(format!(
                    "CreatePseudoConsole failed with HRESULT {status:#x}"
                )));
            }
            // The console holds its own references to these ends; the host's
            // copies are released once a client attaches, in `spawn`.
            Ok((
                Self {
                    hpc,
                    job: None,
                    input_read,
                    output_write,
                },
                file_from(input_write),
                file_from(output_read),
            ))
        }

        /// Tells the console its new size.
        pub fn resize(&self, cols: usize, rows: usize) -> io::Result<()> {
            let size = Coord {
                x: i16::try_from(cols).unwrap_or(i16::MAX),
                y: i16::try_from(rows).unwrap_or(i16::MAX),
            };
            // SAFETY: the handle is owned and valid.
            let status = unsafe { ResizePseudoConsole(self.hpc, size) };
            if status != S_OK {
                return Err(io::Error::other(format!(
                    "ResizePseudoConsole failed with HRESULT {status:#x}"
                )));
            }
            Ok(())
        }

        /// Spawns a child attached to this console with `environment` as its
        /// `KEY=value` block. Returns the process handle.
        pub fn spawn(
            &mut self,
            command_line: &[u16],
            environment: &[u16],
            directory: Option<&[u16]>,
        ) -> io::Result<StdHandle> {
            use std::os::windows::io::{FromRawHandle, OwnedHandle};

            let environment_ptr: *const core::ffi::c_void = if environment.is_empty() {
                std::ptr::null()
            } else {
                environment.as_ptr().cast()
            };
            let creation_flags = if environment.is_empty() {
                EXTENDED_STARTUPINFO_PRESENT
            } else {
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT
            };
            let hpc = self.hpc;
            let mut last_error = None;
            // Store packages and app execution aliases reject
            // PROC_THREAD_ATTRIBUTE_JOB_LIST with ERROR_ACCESS_DENIED when
            // launched from an unpackaged process. Retrying without the job
            // keeps Store PowerShell working; `kill` still terminates the
            // process handle directly.
            for use_job in [true, false] {
                let job = if use_job {
                    // SAFETY: null pointers request an unnamed job with default
                    // security.
                    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
                    if raw.is_null() {
                        return Err(io::Error::last_os_error());
                    }
                    // SAFETY: CreateJobObjectW returned a new, owned handle.
                    Some(unsafe { OwnedHandle::from_raw_handle(raw) })
                } else {
                    None
                };
                let mut attributes = ProcThreadAttributes::new(hpc, job.as_ref())?;
                let mut attempt = command_line.to_vec();
                let startup = StartupInfoExW {
                    info: zeroed_startup_info(std::mem::size_of::<StartupInfoExW>() as u32),
                    attribute_list: attributes.as_mut_ptr(),
                };
                let mut information = ProcessInformation {
                    process: std::ptr::null_mut(),
                    thread: std::ptr::null_mut(),
                    process_id: 0,
                    thread_id: 0,
                };
                // SAFETY: every pointer is valid or null; the wide command line
                // is mutable as the API may write and the environment block
                // stays valid for the call; the startup struct is extended, so
                // the flag is set and the `size` field already says
                // `StartupInfoExW`. The pseudo-console attribute gives the
                // client its standard handles, so no handle inheritance is
                // needed here. A wide environment block is only understood
                // when CREATE_UNICODE_ENVIRONMENT is set; without it
                // CreateProcessW reads the UTF-16 units as an ANSI block and
                // rejects the call with ERROR_INVALID_PARAMETER. Handle
                // inheritance stays off: the pseudo-console recipe attaches the
                // console's standard handles to the child instead.
                let spawned = unsafe {
                    CreateProcessW(
                        std::ptr::null(),
                        attempt.as_mut_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        0,
                        creation_flags,
                        environment_ptr,
                        directory.map_or(std::ptr::null(), |path| path.as_ptr()),
                        &startup.info,
                        &mut information,
                    )
                };
                if spawned == 0 {
                    let error = io::Error::last_os_error();
                    if use_job && error.raw_os_error() == Some(ERROR_ACCESS_DENIED) {
                        last_error = Some(error);
                        continue;
                    }
                    return Err(io::Error::new(
                        error.kind(),
                        format!("CreateProcessW failed: {error}"),
                    ));
                }
                // SAFETY: the attribute list is dropped after this scope, the
                // thread handle is owned, and the host's copies of the console
                // ends are owned and closed here: the console has its own by
                // now, and keeping these open would hide the end-of-stream the
                // reader waits for when the child exits.
                unsafe {
                    CloseHandle(information.thread);
                    CloseHandle(std::mem::take(&mut self.input_read));
                    CloseHandle(std::mem::take(&mut self.output_write));
                }
                self.job = job;
                return Ok(information.process);
            }
            let error = last_error.expect("the job attempt records its error");
            Err(io::Error::new(
                error.kind(),
                format!("CreateProcessW failed: {error}"),
            ))
        }

        /// Whether the child exited. Returns its code when it did.
        // The handle is an opaque kernel object that only its own API
        // touches; `not_unsafe_ptr_arg_deref` cannot see the SAFETY contract
        // documented above each call.
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub fn try_wait(&self, process: StdHandle) -> io::Result<Option<u32>> {
            // SAFETY: the handle is owned and valid.
            if unsafe { WaitForSingleObject(process, 0) } != WAIT_OBJECT_0 {
                return Ok(None);
            }
            let mut code = 0u32;
            // SAFETY: the handle is owned and valid.
            if unsafe { GetExitCodeProcess(process, &mut code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(code))
        }

        /// Terminates the child.
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        pub fn kill(&self, process: StdHandle) {
            use std::os::windows::io::AsRawHandle;
            if let Some(job) = &self.job {
                // SAFETY: this is the job owned by this pseudo-console.
                unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
            }
            // SAFETY: the handle is owned; TerminateProcess is best effort and
            // the wait guarantees the handle is signalled before reuse.
            unsafe {
                TerminateProcess(process, 1);
                WaitForSingleObject(process, INFINITE);
                CloseHandle(process);
            }
        }
    }

    impl Drop for Conpty {
        fn drop(&mut self) {
            // SAFETY: the console and any ends still owned here are owned
            // exactly once, and the closed console no longer uses them.
            unsafe {
                ClosePseudoConsole(self.hpc);
                for handle in [self.input_read, self.output_write] {
                    if !handle.is_null() {
                        CloseHandle(handle);
                    }
                }
            }
        }
    }

    fn open_pipe() -> io::Result<(StdHandle, StdHandle)> {
        let mut read = std::ptr::null_mut();
        let mut write = std::ptr::null_mut();
        // `CreatePseudoConsole` takes its own references to these ends, so the
        // handles stay private to this process instead of being inherited.
        // SAFETY: two caller-owned handle slots; NULL attributes mean the
        // default, non-inheritable handles.
        if unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((read, write))
    }

    fn file_from(handle: StdHandle) -> std::fs::File {
        use std::os::windows::io::FromRawHandle;
        // SAFETY: the handle was created by CreatePipe and is owned from here.
        unsafe { std::fs::File::from_raw_handle(handle) }
    }

    fn zeroed_startup_info(size: u32) -> StartupInfoW {
        StartupInfoW {
            size,
            reserved: std::ptr::null_mut(),
            desktop: std::ptr::null_mut(),
            title: std::ptr::null_mut(),
            x: 0,
            y: 0,
            x_size: 0,
            y_size: 0,
            x_count_chars: 0,
            y_count_chars: 0,
            fill_attribute: 0,
            // The three invalid handles stop the client from inheriting this
            // process's stdout and stderr. In CI those are the runner's pipes,
            // so the shell would write there instead of into the pseudo
            // console and the host would only ever see the console's own
            // start-up sequences. The console subsystem replaces the invalid
            // values with the handles the pseudo console hands out.
            flags: STARTF_USESTDHANDLES,
            show_window: 0,
            reserved2: 0,
            reserved3: std::ptr::null_mut(),
            std_input: INVALID_HANDLE_VALUE,
            std_output: INVALID_HANDLE_VALUE,
            std_error: INVALID_HANDLE_VALUE,
        }
    }
}

#[cfg(windows)]
pub use windows_glue::{Conpty, RawModes as RawMode, window_size};

/// Restores the original terminal state when dropped.
#[cfg(unix)]
#[derive(Debug)]
pub struct RawMode {
    fd: RawFd,
    original: Termios,
}

#[cfg(unix)]
impl RawMode {
    /// Puts the terminal into raw mode: no echo, no line buffering, no signal
    /// generation. The previous state is restored on drop.
    pub fn enable(fd: RawFd) -> io::Result<Self> {
        if !is_tty(fd) {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "not a terminal",
            ));
        }
        // SAFETY: `termios` is plain old data; zeroing is a valid initial state.
        let mut original: Termios = unsafe { std::mem::zeroed() };
        // SAFETY: the descriptor is a terminal and the pointer is valid.
        if unsafe { tcgetattr(fd, std::ptr::addr_of_mut!(original)) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut raw = original;
        // SAFETY: `cfmakeraw` mutates a caller-owned struct in place.
        unsafe { cfmakeraw(std::ptr::addr_of_mut!(raw)) };
        // SAFETY: same as above for `tcsetattr`.
        if unsafe { tcsetattr(fd, platform::TCSANOW, std::ptr::addr_of!(raw)) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, original })
    }
}

#[cfg(unix)]
impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: restores a snapshot previously returned by `tcgetattr`.
        unsafe {
            tcsetattr(
                self.fd,
                platform::TCSANOW,
                std::ptr::addr_of!(self.original),
            );
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn desktop_session_leader_keeps_the_pty_for_the_shell() {
    use std::process::Command;
    const CHILD: &str = "WEFT_SESSION_LEADER_TEST";
    if std::env::var_os(CHILD).is_some() {
        assert!(File::open("/dev/tty").is_err());
        let (_master, _slave, _) = open_pty().expect("open PTY");
        assert!(
            File::open("/dev/tty").is_err(),
            "desktop acquired the shell PTY"
        );
        return;
    }
    let status = Command::new("setsid")
        .args(["--fork", "--wait"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "sys::desktop_session_leader_keeps_the_pty_for_the_shell",
        ])
        .env(CHILD, "1")
        .status()
        .expect("run as a desktop session leader");
    assert!(status.success(), "desktop exited with {status}");
}
