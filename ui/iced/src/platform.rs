//! Desktop process and renderer settings.
#[cfg(target_os = "linux")]
mod linux {
    use std::{env, os::unix::process::CommandExt, process::Command};

    const AUTO: &str = "WEFT_AUTO_GL";
    const RETRY: &str = "--weft-retry-default-renderer";

    fn prefer_gl(wayland: bool, explicit: bool, retry: bool) -> bool {
        wayland && !explicit && !retry
    }

    pub(super) fn run(start: fn() -> iced::Result) -> iced::Result {
        let retry = env::args_os().any(|arg| arg == RETRY);
        if prefer_gl(
            env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()),
            env::var_os("WGPU_BACKEND").is_some(),
            retry,
        ) && let Ok(path) = env::current_exe()
        {
            // exec keeps the PID, avoids a resident launcher and sets the
            // environment before any renderer or worker threads start.
            let _ = Command::new(path)
                .args(env::args_os().skip(1))
                .env("WGPU_BACKEND", "gl")
                .env(AUTO, "1")
                .exec();
        }
        let result = start();
        if matches!(result, Err(iced::Error::GraphicsCreationFailed(_)))
            && !retry
            && env::var_os(AUTO).is_some()
            && env::var("WGPU_BACKEND").as_deref() == Ok("gl")
            && let Ok(path) = env::current_exe()
        {
            // Winit cannot build a second event loop in the same process.
            let _ = Command::new(path)
                .args(env::args_os().skip(1))
                .arg(RETRY)
                .env_remove(AUTO)
                .env_remove("WGPU_BACKEND")
                .exec();
        }
        result
    }

    #[test]
    fn only_wayland_without_an_override_tries_gl_once() {
        assert!(prefer_gl(true, false, false));
        assert!(!prefer_gl(true, true, false));
        assert!(!prefer_gl(false, false, false));
        assert!(!prefer_gl(true, false, true));
    }
}

pub fn run(start: fn() -> iced::Result) -> iced::Result {
    #[cfg(target_os = "linux")]
    return linux::run(start);
    #[cfg(not(target_os = "linux"))]
    start()
}

pub(crate) fn git_command() -> std::process::Command {
    let command = std::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = command;
        command.creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(windows))]
    command
}
