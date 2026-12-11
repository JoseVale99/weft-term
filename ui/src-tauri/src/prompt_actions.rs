//! Read-only choices for the terminal prompt. The UI executes the chosen
//! command at once, so every choice carries a complete, quoted command.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::session::DesktopSessions;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceKind {
    Directory,
    Branch,
    Node,
}

#[derive(Serialize)]
pub struct Choice {
    label: String,
    command: String,
}

#[tauri::command]
pub async fn prompt_choices(
    state: tauri::State<'_, Arc<DesktopSessions>>,
    id: u64,
    kind: ChoiceKind,
) -> Result<Vec<Choice>, String> {
    let sessions = Arc::clone(state.inner());
    crate::background(move || {
        let shell = sessions.shell(id)?;
        let Some(cwd) = sessions.cwd(id)? else {
            return Ok(Vec::new());
        };
        let cwd = Path::new(&cwd);
        match kind {
            ChoiceKind::Directory => directories(cwd, &shell),
            ChoiceKind::Branch => Ok(branches(cwd, &shell)),
            ChoiceKind::Node => Ok(node_versions(&shell)),
        }
    })
    .await
}

fn quote(value: &str, shell: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    let escaped = match shell {
        "bash" | "zsh" | "sh" => value.replace('\'', "'\"'\"'"),
        "fish" => value.replace('\\', "\\\\").replace('\'', "\\'"),
        "pwsh" | "powershell" => {
            value.replace(['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'], "''")
        }
        _ => return None,
    };
    Some(format!("'{escaped}'"))
}

fn directory_choice(label: String, path: &Path, shell: &str) -> Option<Choice> {
    let path = quote(path.to_str()?, shell)?;
    let command = match shell {
        "pwsh" | "powershell" => format!("Set-Location -LiteralPath {path}"),
        _ => format!("cd -- {path}"),
    };
    Some(Choice { label, command })
}

fn directories(cwd: &Path, shell: &str) -> Result<Vec<Choice>, String> {
    let mut children: Vec<_> = cwd
        .read_dir()
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            directory_choice(entry.file_name().into_string().ok()?, &entry.path(), shell)
        })
        .collect();
    children.sort_unstable_by(|a, b| a.label.cmp(&b.label));
    if let Some(parent) = cwd
        .parent()
        .and_then(|path| directory_choice("..".into(), path, shell))
    {
        children.insert(0, parent);
    }
    Ok(children)
}

fn branches(cwd: &Path, shell: &str) -> Vec<Choice> {
    let Ok(output) = crate::project::platform::git()
        .args(["for-each-ref", "--format=%(refname:short)", "refs/heads/"])
        .current_dir(cwd)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok())
        .filter(|name| !name.is_empty() && !name.starts_with('-'))
        .filter_map(|name| {
            Some(Choice {
                label: name.into(),
                command: format!("git switch --no-guess -- {}", quote(name, shell)?),
            })
        })
        .collect()
}

fn node_version(name: &str) -> Option<[u32; 3]> {
    let mut parts = name.strip_prefix('v')?.split('.');
    let mut version = [0; 3];
    for number in &mut version {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

/// Build the command for a version. nvm-windows persists the active version
/// itself; nvm for POSIX shells forgets it, so also save it as the default.
fn node_choice(version: &str, shell: &str) -> Choice {
    let command = match shell {
        "pwsh" | "powershell" => format!("nvm use {version}"),
        _ => format!("nvm use {version} && nvm alias default {version}"),
    };
    Choice {
        label: format!("v{version}"),
        command,
    }
}

fn node_versions(shell: &str) -> Vec<Choice> {
    let Some(root) = (match shell {
        "pwsh" | "powershell" => std::env::var_os("NVM_HOME").map(PathBuf::from),
        "bash" | "zsh" | "sh" | "fish" => std::env::var_os("NVM_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".nvm")))
            .map(|root| root.join("versions/node")),
        _ => None,
    }) else {
        return Vec::new();
    };
    let mut versions: Vec<_> = root
        .read_dir()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| node_version(entry.file_name().to_str()?))
        .collect();
    versions.sort_unstable_by(|a, b| b.cmp(a));
    versions.dedup();
    versions
        .into_iter()
        .map(|[major, minor, patch]| node_choice(&format!("{major}.{minor}.{patch}"), shell))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_quote_shell_metacharacters_and_reject_terminal_controls() {
        assert_eq!(
            quote("a'$(echo b)", "bash").as_deref(),
            Some("'a'\"'\"'$(echo b)'")
        );
        assert_eq!(quote("a'b", "fish").as_deref(), Some("'a\\'b'"));
        assert_eq!(quote("a'b", "pwsh").as_deref(), Some("'a''b'"));
        assert!(quote("a\nb", "bash").is_none());
        assert!(quote("normal", "cmd").is_none());
    }

    #[test]
    fn only_complete_installed_node_versions_can_be_prepared() {
        assert_eq!(node_version("v22.23.0"), Some([22, 23, 0]));
        for invalid in ["v22", "22.23.0", "v22.23.0-beta", "v+22.23.0", "v22.23.0.1"] {
            assert!(node_version(invalid).is_none());
        }
    }

    #[test]
    fn node_choices_save_the_version_as_default_outside_windows() {
        assert_eq!(
            node_choice("22.23.0", "bash").command,
            "nvm use 22.23.0 && nvm alias default 22.23.0"
        );
        assert_eq!(node_choice("22.23.0", "pwsh").command, "nvm use 22.23.0");
        assert_eq!(node_choice("22.23.0", "bash").label, "v22.23.0");
    }
}
