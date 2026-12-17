//! Prompt actions execute quoted commands. Command suggestions only insert text.

use std::path::{Path, PathBuf};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Command,
    Directory,
    Branch,
    Node,
}
#[derive(Debug, Clone)]
pub struct Choice {
    pub label: String,
    pub command: String,
}
pub fn choices(kind: Kind, cwd: &Path, shell: &str) -> Result<Vec<Choice>, String> {
    match kind {
        Kind::Command => Ok(commands(std::iter::empty())),
        Kind::Directory => directories(cwd, shell),
        Kind::Branch => Ok(branches(cwd, shell)),
        Kind::Node => Ok(node_versions(shell)),
    }
}
// Only use executable names from this pane. Never surface arguments, tokens
// or control sequences from the shell transcript.
pub fn commands<'a>(history: impl Iterator<Item = &'a str>) -> Vec<Choice> {
    let mut names = Vec::new();
    for name in history
        .take(100)
        .filter_map(|line| line.split_whitespace().next())
        .chain([
            "git status",
            "git diff",
            "git log",
            "git switch",
            "cargo build",
            "cargo test",
            "cargo run",
            "npm run dev",
            "npm test",
            "php artisan serve",
            "docker compose ps",
            "ls",
            "pwd",
            "cd",
            "vim",
            "htop",
            "opencode",
        ])
    {
        if name.len() <= 64
            && name.starts_with(|c: char| c.is_ascii_alphanumeric())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._- ".contains(&b))
            && !names.iter().any(|c: &Choice| c.label == name)
        {
            names.push(Choice {
                label: name.into(),
                command: name.into(),
            });
        }
    }
    names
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
    let Ok(output) = std::process::Command::new("git")
        .args(["for-each-ref", "--format=%(refname:strip=2)", "refs/heads/"])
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
        .map(|name| name.trim_end_matches('\r'))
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

// Change only the selected shell. Do not change the user’s default alias.
fn node_choice(version: &str) -> Choice {
    Choice {
        label: format!("v{version}"),
        command: format!("nvm use {version}"),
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
        .map(|[major, minor, patch]| node_choice(&format!("{major}.{minor}.{patch}")))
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
    fn node_choice_only_switches_the_current_session() {
        assert_eq!(node_choice("22.23.0").command, "nvm use 22.23.0");
    }
}
