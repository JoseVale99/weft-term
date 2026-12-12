//! Startup hooks for desktop prompt and listing customization.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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

    pub fn preferences(&self) -> Result<weft_config::Desktop, String> {
        weft_config::Config::load(&self.config)
            .map(|config| config.desktop)
            .map_err(|error| error.to_string())
    }

    fn scripts(&self) -> Result<&Path, String> {
        self.scripts
            .get_or_init(|| {
                let directory = std::path::absolute(self.config.with_file_name("shell-startup"))
                    .map_err(|error| error.to_string())?;
                std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
                let listing = format!(
                    "if [ \"$WEFT_LISTING_ICONS\" = 1 ]; then\n{}\nfi",
                    include_str!("shell/listing.sh")
                );
                let prompt = include_str!("shell/prompt.sh");
                let bash = format!(
                    "if [ -r \"$HOME/.bashrc\" ]; then . \"$HOME/.bashrc\"; fi\n{prompt}\n{}\n{}\n{listing}",
                    include_str!("../../../shell/weft.bash"),
                    include_str!("shell/prompt.bash")
                );
                let zsh = format!(
                    "{}\n{prompt}\n{}\n{}\n{listing}",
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
        if !preferences.listing_icons
            && !preferences.terminal_context
            && !(cfg!(windows) && matches!(name.as_str(), "pwsh" | "powershell"))
        {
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
                        include_str!("shell/prompt.fish"),
                        "\n",
                        include_str!("../../../shell/weft.fish"),
                        "\n",
                        "if test \"$WEFT_LISTING_ICONS\" = 1\n",
                        include_str!("shell/listing.fish"),
                        "\nend"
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
            _ => {}
        }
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
