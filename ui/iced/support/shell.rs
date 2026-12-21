//! Startup hooks for desktop prompt and listing customization.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub label: String,
    pub value: Option<String>,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub(crate) fn known() -> &'static [Choice] {
    static CHOICES: OnceLock<Vec<Choice>> = OnceLock::new();
    CHOICES.get_or_init(|| {
        #[cfg(windows)]
        let installed = [
            ("PowerShell 7", powershell7()),
            ("Windows PowerShell", windows_powershell()),
            ("CMD", cmd()),
        ];
        #[cfg(not(windows))]
        let installed = ["Zsh", "Bash", "Fish", "sh"]
            .map(|name| (name, unix_shell(&name.to_ascii_lowercase())));
        installed
            .into_iter()
            .filter_map(|(label, value)| {
                value.map(|path| Choice {
                    label: label.into(),
                    value: Some(path),
                })
            })
            .collect()
    })
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("com"))
    }
}

pub(crate) fn find_executable(value: &str) -> Option<String> {
    let path = Path::new(value);
    if value.is_empty() {
        return None;
    }
    if path.is_absolute() || path.components().count() > 1 {
        return executable(path).then(|| value.to_owned());
    }
    #[cfg(windows)]
    let with_extension = path.extension().is_none().then(|| format!("{value}.exe"));
    #[cfg(windows)]
    let value = with_extension.as_deref().unwrap_or(value);
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(value))
        .find(|file| executable(file))
        .and_then(|file| file.into_os_string().into_string().ok())
}

#[cfg(not(windows))]
fn unix_shell(name: &str) -> Option<String> {
    ["/bin", "/usr/bin"]
        .into_iter()
        .map(|directory| Path::new(directory).join(name))
        .find(|path| executable(path))
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| find_executable(name))
}

#[cfg(unix)]
fn login_shell() -> Option<String> {
    fn read(program: &str, args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        output.status.success().then_some(())?;
        String::from_utf8(output.stdout).ok()
    }
    let user = read("/usr/bin/id", &["-un"])?;
    let user = user.trim();
    #[cfg(target_os = "macos")]
    {
        let entry = read("/usr/bin/dscacheutil", &["-q", "user", "-a", "name", user])?;
        entry
            .lines()
            .find_map(|line| find_executable(line.strip_prefix("shell:")?.trim()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let entry = read("/usr/bin/getent", &["passwd", user])
            .or_else(|| std::fs::read_to_string("/etc/passwd").ok())?;
        entry.lines().find_map(|line| {
            let (entry_user, _) = line.split_once(':')?;
            if entry_user != user {
                return None;
            }
            find_executable(line.split(':').nth(6)?)
        })
    }
}

pub(crate) fn default_shell() -> String {
    static AUTO: OnceLock<String> = OnceLock::new();
    AUTO.get_or_init(|| {
        #[cfg(windows)]
        {
            powershell7()
                .or_else(windows_powershell)
                .or_else(cmd)
                .unwrap_or_else(|| "cmd.exe".into())
        }
        #[cfg(unix)]
        {
            unix_shell("zsh")
                .or_else(login_shell)
                .or_else(|| {
                    std::env::var("SHELL")
                        .ok()
                        .and_then(|shell| find_executable(&shell))
                })
                .unwrap_or_else(|| "/bin/sh".into())
        }
    })
    .clone()
}

/// Keep explicit config as-is at launch (even if not known by the UI).
pub(crate) fn selected(configured: Option<&str>) -> String {
    configured.map(str::to_owned).unwrap_or_else(default_shell)
}

pub(crate) fn should_open_after_save(before: Option<&str>, after: Option<&str>) -> bool {
    before != after && !equivalent(&selected(before), &selected(after))
}

pub(crate) fn equivalent(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    if a == b {
        return true;
    }
    let a = find_executable(a);
    let b = find_executable(b);
    match (a, b) {
        (Some(a), Some(b)) => {
            #[cfg(windows)]
            if a.eq_ignore_ascii_case(&b) {
                return true;
            }
            if a == b {
                return true;
            }
            let (a, b) = (Path::new(&a), Path::new(&b));
            // Shells can change behavior based on argv[0], e.g. sh vs bash.
            a.file_name() == b.file_name()
                && std::fs::canonicalize(a)
                    .ok()
                    .zip(std::fs::canonicalize(b).ok())
                    .is_some_and(|(a, b)| a == b)
        }
        _ => false,
    }
}

#[cfg(windows)]
fn cmd() -> Option<String> {
    std::env::var("COMSPEC")
        .ok()
        .and_then(|path| find_executable(&path))
        .or_else(|| {
            std::env::var_os("SystemRoot").and_then(|root| {
                first_existing([PathBuf::from(root).join("System32").join("cmd.exe")])
            })
        })
        .or_else(|| find_executable("cmd.exe"))
}

#[cfg(any(windows, test))]
fn executable_in_path(path: &str, executable: &str) -> Option<String> {
    path.split(';')
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .map(|entry| Path::new(entry).join(executable))
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn first_existing(paths: impl IntoIterator<Item = PathBuf>) -> Option<String> {
    paths
        .into_iter()
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn powershell7() -> Option<String> {
    if let Some(path) = std::env::var_os("PATH")
        && let Some(shell) = executable_in_path(&path.to_string_lossy(), "pwsh.exe")
    {
        return Some(shell);
    }
    let installed = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|directory| {
            PathBuf::from(directory)
                .join("PowerShell")
                .join("7")
                .join("pwsh.exe")
        });
    if let Some(shell) = first_existing(installed) {
        return Some(shell);
    }
    let store = std::env::var_os("LOCALAPPDATA").map(|directory| {
        PathBuf::from(directory)
            .join("Microsoft")
            .join("WindowsApps")
            .join("pwsh.exe")
    });
    first_existing(store)
}

#[cfg(windows)]
fn windows_powershell() -> Option<String> {
    if let Some(path) = std::env::var_os("PATH")
        && let Some(shell) = executable_in_path(&path.to_string_lossy(), "powershell.exe")
    {
        return Some(shell);
    }
    let system = ["SystemRoot", "windir"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|directory| {
            PathBuf::from(directory)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        });
    first_existing(system)
}

#[derive(Default)]
pub(super) struct Startup {
    pub args: Vec<String>,
    pub env: Vec<(&'static str, String)>,
}

pub(super) struct ShellIntegration {
    config: PathBuf,
    scripts: OnceLock<Result<PathBuf, String>>,
}

impl ShellIntegration {
    pub fn new(config: PathBuf) -> Self {
        Self {
            config,
            scripts: OnceLock::new(),
        }
    }

    pub fn config_path(&self) -> &Path {
        &self.config
    }
    fn scripts(&self) -> Result<&Path, String> {
        self.scripts
            .get_or_init(|| {
                let directory = std::path::absolute(self.config_path().with_file_name("shell-startup"))
                    .map_err(|error| error.to_string())?;
                std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
                let listing = include_str!("shell/listing.sh");
                let settings = include_str!("shell/settings.sh");
                let prompt = include_str!("shell/prompt.sh");
                let bash = format!(
                    "if [ -r \"$HOME/.bashrc\" ]; then . \"$HOME/.bashrc\"; fi\n{settings}\n{prompt}\n{listing}\n{}\n{}",
                    include_str!("../../../shell/weft.bash"),
                    include_str!("shell/prompt.bash")
                );
                let zsh = format!(
                    "{}\n{settings}\n{prompt}\n{listing}\n{}\n{}",
                    include_str!("shell/zshrc"),
                    include_str!("../../../shell/weft.zsh"),
                    include_str!("shell/prompt.zsh")
                );
                std::fs::write(directory.join("bashrc"), bash)
                    .and_then(|()| std::fs::write(directory.join(".zshrc"), zsh))
                    .and_then(|()| {
                        std::fs::write(directory.join(".zshenv"), include_str!("shell/zshenv"))
                    })
                    .map_err(|error| error.to_string())?;
                Ok(directory)
            })
            .as_deref()
            .map_err(Clone::clone)
    }

    pub fn startup(
        &self,
        executable: &str,
        preferences: &weft_config::Desktop,
    ) -> Result<Startup, String> {
        let name = Path::new(executable)
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut startup = Startup::default();
        // Windows shells need a directory report even with their native prompt.
        #[cfg(windows)]
        if name == "cmd" {
            let prompt = std::env::var("PROMPT").unwrap_or_else(|_| "$P$G".into());
            let report = r"$E]7;$P$E\";
            if !prompt.starts_with(report) {
                startup.env.push(("PROMPT", format!("{report}{prompt}")));
            }
            return Ok(startup);
        }
        match name.as_str() {
            "bash" => {
                startup.args = vec![
                    "--rcfile".into(),
                    self.scripts()?
                        .join("bashrc")
                        .to_string_lossy()
                        .into_owned(),
                    "-i".into(),
                ];
            }
            "zsh" => {
                let original = std::env::var("ZDOTDIR").ok();
                startup.args.push("-i".into());
                startup.env = vec![
                    (
                        "WEFT_USER_ZDOTDIR_SET",
                        if original.is_some() { "1" } else { "0" }.into(),
                    ),
                    ("WEFT_USER_ZDOTDIR", original.unwrap_or_default()),
                    ("ZDOTDIR", self.scripts()?.to_string_lossy().into_owned()),
                ];
                if preferences.terminal_context {
                    startup
                        .env
                        .push(("POWERLEVEL9K_INSTANT_PROMPT", "off".into()));
                }
            }
            "fish" => {
                startup.args = vec![
                    "-i".into(),
                    "-C".into(),
                    concat!(
                        include_str!("shell/settings.fish"),
                        "\n",
                        include_str!("shell/prompt.fish"),
                        "\n",
                        include_str!("../../../shell/weft.fish"),
                        "\n",
                        include_str!("shell/listing.fish"),
                        "\n__weft_refresh_listing"
                    )
                    .into(),
                ];
            }
            "pwsh" | "powershell" => {
                startup.args = vec![
                    "-NoLogo".into(),
                    "-NoExit".into(),
                    "-Command".into(),
                    include_str!("shell/listing.ps1").into(),
                ];
            }
            _ => return Ok(startup),
        }
        startup.env.push((
            "WEFT_SHELL_OPTIONS",
            std::path::absolute(self.config_path().with_file_name("shell-options"))
                .map_err(|error| error.to_string())?
                .to_string_lossy()
                .into_owned(),
        ));
        startup.env.extend(
            [
                ("WEFT_LISTING_ICONS", preferences.listing_icons),
                ("WEFT_TERMINAL_CONTEXT", preferences.terminal_context),
                ("WEFT_PROMPT_HOST", preferences.prompt_host),
                ("WEFT_PROMPT_USER", preferences.prompt_user),
                ("WEFT_PROMPT_TIME", preferences.prompt_time),
                ("WEFT_PROMPT_NODE", preferences.prompt_node),
                (
                    "WEFT_PROMPT_HIDE_DIRECTORY",
                    preferences.prompt_hide_directory,
                ),
                ("WEFT_PROMPT_HIDE_GIT", preferences.prompt_hide_git),
            ]
            .map(|(name, enabled)| (name, if enabled { "1" } else { "0" }.into())),
        );
        startup.env.push((
            "WEFT_PROMPT_SYMBOL",
            preferences.prompt_symbol.text().into(),
        ));
        Ok(startup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_selection_keeps_explicit_config_and_does_not_duplicate_automatic() {
        let automatic = default_shell();
        assert_eq!(selected(Some("custom")), "custom");
        assert_eq!(selected(None), automatic);
        assert!(!should_open_after_save(None, None));
        assert!(!should_open_after_save(None, Some(&automatic)));
        assert!(!should_open_after_save(Some(&automatic), None));
        assert!(should_open_after_save(Some("custom"), None));
        assert!(should_open_after_save(Some("custom"), Some("another")));
    }

    #[cfg(unix)]
    #[test]
    fn validates_executability_and_keeps_shell_invocation_name() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let directory = tempfile::tempdir().unwrap();
        let shell = directory.path().join("shell with spaces");
        std::fs::File::create(&shell).unwrap();
        assert!(find_executable(shell.to_str().unwrap()).is_none());
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o700)).unwrap();
        let alias = directory.path().join("sh");
        symlink(&shell, &alias).unwrap();
        assert_eq!(
            find_executable(shell.to_str().unwrap()).as_deref(),
            shell.to_str()
        );
        assert!(!equivalent(
            shell.to_str().unwrap(),
            alias.to_str().unwrap()
        ));
    }

    #[test]
    fn supported_hooks_are_installed_even_when_personalization_starts_off() {
        let dir = tempfile::tempdir().unwrap();
        let hooks = ShellIntegration::new(dir.path().join("config.toml"));
        let prefs = weft_config::Desktop {
            listing_icons: false,
            terminal_context: false,
            ..Default::default()
        };
        for shell in ["bash", "zsh", "fish", "pwsh"] {
            let startup = hooks.startup(shell, &prefs).unwrap();
            assert!(!startup.args.is_empty());
            assert!(startup.env.iter().any(|(name, value)| {
                *name == "WEFT_SHELL_OPTIONS" && Path::new(value).ends_with("shell-options")
            }));
        }
        assert!(hooks.startup("sh", &prefs).unwrap().env.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn bash_settings_change_without_replacing_prompt_or_aliases_permanently() {
        let dir = tempfile::tempdir().unwrap();
        let output = std::process::Command::new("bash")
            .args([
                "--noprofile",
                "--norc",
                "-c",
                concat!(
                    r#"PS1='profile> '
alias ls='printf user-listing'
WEFT_TERMINAL_CONTEXT=0 WEFT_LISTING_ICONS=0
"#,
                    include_str!("shell/settings.sh"),
                    "\n",
                    include_str!("shell/listing.sh"),
                    "\n",
                    include_str!("shell/prompt.bash"),
                    r#"
refresh() { __weft_read_options; __weft_refresh_listing; __weft_input_prompt >/dev/null; }
printf '%s\n' 110000112 > "$WEFT_SHELL_OPTIONS"
refresh
[[ $PS1 = ': ' && $(alias ls) = *'__weft_ls'* ]] || exit 1
printf '%s\n' invalid > "$WEFT_SHELL_OPTIONS"
refresh
[[ $PS1 = ': ' ]] || exit 2
printf '%s\n' 000000110 > "$WEFT_SHELL_OPTIONS"
refresh
[[ $PS1 = 'profile> ' && $(alias ls) = *'user-listing'* ]] || exit 3
"#,
                ),
            ])
            .env("WEFT_SHELL_OPTIONS", dir.path().join("shell-options"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "exit: {}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn weft_zsh_prompt_suspends_and_restores_powerlevel10k() {
        if find_executable("zsh").is_none() {
            return;
        }
        let output = std::process::Command::new("zsh")
            .args([
                "-f",
                "-c",
                concat!(
                    r#"PROMPT='native> '
autoload -Uz add-zsh-hook
__p9k_enabled=1
function prompt_powerlevel9k_teardown() { __p9k_enabled=0; }
function prompt_powerlevel9k_setup() { __p9k_enabled=1; PROMPT='fallback> '; }
function _p9k_precmd_first() { :; }
function _p9k_precmd() { PROMPT='native> '; }
function __weft_read_options() { :; }
function __weft_refresh_listing() { :; }
WEFT_TERMINAL_CONTEXT=1 WEFT_PROMPT_SYMBOL=':'
"#,
                    include_str!("shell/prompt.zsh"),
                    r#"
[[ $__p9k_enabled = 0 ]] || exit 1
__weft_input_prompt >/dev/null
[[ $PROMPT = ': ' ]] || exit 2
WEFT_TERMINAL_CONTEXT=0
__weft_input_prompt >/dev/null
[[ $__p9k_enabled = 1 && $PROMPT = 'native> ' ]] || exit 3
WEFT_TERMINAL_CONTEXT=1
__weft_input_prompt >/dev/null
[[ $__p9k_enabled = 0 && $PROMPT = ': ' ]] || exit 4
"#,
                ),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "exit: {}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn executable_lookup_checks_each_path_entry_and_strips_quotes() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let executable = directory.path().join("pwsh.exe");
        std::fs::write(&executable, "").expect("executable placeholder");
        let missing = directory.path().join("missing");
        let path = format!("\"{}\";;{}", missing.display(), directory.path().display());
        assert_eq!(
            executable_in_path(&path, "pwsh.exe"),
            Some(executable.to_string_lossy().into_owned())
        );
        assert_eq!(executable_in_path(&path, "powershell.exe"), None);
    }
}
