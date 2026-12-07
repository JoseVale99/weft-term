//! Weft: a native terminal with agents, written in Rust.
//!
//! Commands:
//!
//! - `weft` GPU window when a display is reachable, otherwise the full-screen
//!   TUI; the block shell when stdin is not a terminal
//! - `weft tui` full-screen TUI on a pseudo-terminal
//! - `weft gpu` GPU window (fails when there is no display or adapter)
//! - `weft run <cmd>`   run one command and report its block
//! - `weft shell`       block shell without a pseudo-terminal
//! - `weft integration` print the shell integration script for bash/zsh/fish
//! - `weft help`        command list

mod agent;
mod app;
mod clipboard;
mod gpu;
mod keys;
mod panel;
mod platform;
mod render;
mod repl;
mod search;
mod selection;
mod theme;

use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use weft_config::Config;
use weft_store::Store;
use weft_term::search::{Doc, Index};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Sessions the sidebar lists, newest first, without failing when the store
/// is missing or empty.
pub fn load_sessions(limit: usize) -> Vec<app::SessionItem> {
    Store::open_default()
        .and_then(|store| store.recent_sessions(limit))
        .unwrap_or_default()
        .into_iter()
        .map(|entry| app::SessionItem {
            when: entry.when,
            command: entry.command,
            exit_code: entry.exit_code,
        })
        .collect()
}

/// Assistant configuration, or a readable error when the file is invalid.
pub fn load_agent() -> Result<weft_config::Agent, weft_config::Error> {
    Config::load(config_path()).map(|config| config.agent)
}

/// Workflows configured for the picker.
pub fn load_flows() -> Vec<app::Flow> {
    weft_config::Config::load(config_path())
        .map(|config| config.workflows.iter().map(app::Flow::new).collect())
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None => front_end(),
        Some("run") => run_command(&args[1..]),
        Some("shell") => repl::run(),
        Some("integration") => integration(&args[1..]),
        Some("history") => history(&args[1..]),
        Some("sessions") => sessions(&args[1..]),
        Some("workflow" | "workflows") => workflow(&args[1..]),
        Some("agent") => agent::run(&args[1..]),
        Some("theme" | "themes") => themes(),
        Some("search") => search(&args[1..]),
        Some("export") => export(&args[1..]),
        Some("gpu") => platform::gpu_with_fps(args.iter().any(|arg| arg == "--fps")),
        Some("tui") => interactive(),
        Some("help" | "--help" | "-h") => {
            print_help();
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("weft {VERSION}");
            Ok(())
        }
        Some(other) => {
            eprintln!("weft: unknown command `{other}`");
            eprintln!("Run `weft help` for the command list.");
            Ok(())
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("weft: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Picks the front-end: the GPU window when a display is reachable, the TUI
/// otherwise (or when the GPU one cannot start).
fn front_end() -> io::Result<()> {
    if platform::has_display() {
        match platform::gpu() {
            Ok(()) => return Ok(()),
            Err(error) => {
                eprintln!("weft: gpu front-end unavailable ({error}); using the tui");
            }
        }
    }
    interactive()
}

fn interactive() -> io::Result<()> {
    platform::interactive()
}

fn run_command(args: &[String]) -> io::Result<()> {
    if args.is_empty() {
        eprintln!("usage: weft run <command>");
        return Ok(());
    }
    let line = args.join(" ");
    let code = repl::run_once(&line)?;
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

fn integration(args: &[String]) -> io::Result<()> {
    let shell = args.first().map(String::as_str).unwrap_or_default();
    let script = match shell {
        "bash" => Some(include_str!("../../../shell/weft.bash")),
        "zsh" => Some(include_str!("../../../shell/weft.zsh")),
        "fish" => Some(include_str!("../../../shell/weft.fish")),
        "auto" | "" => {
            println!("weft: choose a shell: bash, zsh or fish");
            println!("  weft integration bash >> ~/.bashrc");
            println!("  weft integration zsh  >> ~/.zshrc");
            println!("  weft integration fish >> ~/.config/fish/config.fish");
            return Ok(());
        }
        other => {
            eprintln!("weft: unsupported shell `{other}` (bash, zsh, fish)");
            return Ok(());
        }
    };
    print!("{}", script.unwrap_or_default());
    Ok(())
}

fn config_path() -> PathBuf {
    if let Some(path) = env::var_os("WEFT_CONFIG") {
        return PathBuf::from(path);
    }
    Store::open_default().map_or_else(
        |_| PathBuf::from("weft.toml"),
        |store| store.root().join("config.toml"),
    )
}

fn workflow(args: &[String]) -> io::Result<()> {
    let config = Config::load(config_path()).map_err(io::Error::other)?;
    match args.first().map(String::as_str) {
        None | Some("list") => {
            if config.workflows.is_empty() {
                println!("weft: no workflows in {}", config_path().display());
            }
            for entry in &config.workflows {
                let params = entry.placeholders();
                let suffix = if params.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", params.join(", "))
                };
                println!("{}{suffix}\t{}", entry.name, entry.description);
            }
        }
        Some("run") => {
            let Some(name) = args.get(1) else {
                eprintln!("usage: weft workflow run <name> [key=value ...]");
                return Ok(());
            };
            let Some(entry) = config.workflows.iter().find(|entry| entry.name == *name) else {
                eprintln!("weft: unknown workflow `{name}`");
                return Ok(());
            };
            let mut owned = Vec::new();
            for argument in &args[2..] {
                let Some((key, value)) = argument.split_once('=') else {
                    eprintln!("weft: expected key=value, got `{argument}`");
                    return Ok(());
                };
                owned.push((key.to_owned(), value.to_owned()));
            }
            let values: Vec<(&str, &str)> = owned
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            let command = entry.expand(&values).map_err(io::Error::other)?;
            let block = repl::execute(&command)?;
            if block.code != 0 {
                std::process::exit(block.code);
            }
        }
        Some(other) => eprintln!("weft: unknown workflow action `{other}` (list, run)"),
    }
    Ok(())
}

fn themes() -> io::Result<()> {
    let config = Config::load(config_path()).map_err(io::Error::other)?;
    let current = crate::theme::resolve_config(&config).name;
    for name in crate::theme::names() {
        let theme = crate::theme::resolve(name);
        let marker = if theme.name == current { "*" } else { " " };
        let (fr, fg, fb) = theme.foreground;
        let (br, bg, bb) = theme.background;
        println!(
            "{marker} {:<12} fg #{fr:02x}{fg:02x}{fb:02x} bg #{br:02x}{bg:02x}{bb:02x}",
            theme.name
        );
        // ANSI 0..=15 as truecolor swatches: two cells per color.
        for (index, (r, g, b)) in theme.palette.iter().enumerate() {
            if index % 8 == 0 {
                print!("{}   ", marker);
            }
            print!("\x1b[48;2;{r};{g};{b}m  \x1b[0m");
            if index % 8 == 7 {
                println!();
            }
        }
    }
    Ok(())
}

/// Writes the session log as Markdown, to stdout or a file.
fn export(args: &[String]) -> io::Result<()> {
    let store = Store::open_default()?;
    let sessions = store.recent_sessions(1_000)?;
    let mut out = String::from("# weft sessions\n\n");
    for entry in &sessions {
        out.push_str(&format!(
            "## {}\n\n```sh\n{}\n```\n\n",
            entry.when, entry.command
        ));
        if let Some(code) = entry.exit_code {
            out.push_str(&format!("exit: {code}\n\n"));
        }
    }
    match args.first() {
        Some(path) => {
            let path = PathBuf::from(path);
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, out)?;
            println!(
                "weft: wrote {} sessions to {}",
                sessions.len(),
                path.display()
            );
        }
        None => print!("{out}"),
    }
    Ok(())
}

/// Searches the commands from the history and the session log.
fn search(args: &[String]) -> io::Result<()> {
    let query = args.join(" ");
    if query.trim().is_empty() {
        eprintln!("usage: weft search <words>");
        return Ok(());
    }
    let store = Store::open_default()?;
    let history = store.load_history(5_000)?;
    let sessions = store.sessions()?;
    let mut docs: Vec<Doc> = Vec::with_capacity(history.len() + sessions.len());
    for (id, text) in history.into_iter().enumerate() {
        docs.push(Doc {
            id: id as u64,
            text,
        });
    }
    let base = docs.len() as u64;
    for (index, entry) in sessions.iter().enumerate() {
        docs.push(Doc {
            id: base + index as u64,
            text: format!("{} {}", entry.command, entry.cwd),
        });
    }
    let index = Index::build(docs);
    let hits = index.search(&query, 20);
    if hits.is_empty() {
        println!("weft: nothing matches `{query}`");
    }
    for hit in hits.iter().rev() {
        println!("{}", hit.text);
    }
    Ok(())
}

fn history(args: &[String]) -> io::Result<()> {
    let store = Store::open_default()?;
    match args.first().map(String::as_str) {
        Some("clear") => {
            store.clear_history()?;
            println!("weft: history cleared");
        }
        None | Some("list") => {
            for (index, entry) in store.load_history(5_000)?.iter().enumerate() {
                println!("{index:4}  {entry}");
            }
        }
        Some(other) => eprintln!("weft: unknown history action `{other}` (list, clear)"),
    }
    Ok(())
}

fn sessions(args: &[String]) -> io::Result<()> {
    let store = Store::open_default()?;
    match args.first().map(String::as_str) {
        Some("clear") => {
            store.clear_sessions()?;
            println!("weft: session log cleared");
        }
        None | Some("list") => {
            for entry in store.sessions()? {
                let command = entry.command.replace('\n', "\\n");
                println!(
                    "{}\t{:+}\t{} ms\t{}\t{}",
                    entry.at, entry.exit, entry.duration_ms, entry.cwd, command
                );
            }
        }
        Some(other) => eprintln!("weft: unknown sessions action `{other}` (list, clear)"),
    }
    Ok(())
}

fn print_help() {
    println!(
        "\
weft {VERSION}
A native terminal with agents, written in Rust.

Usage:
  weft                  interactive terminal
  weft run <command>    run one command and report its block
  weft shell            block shell without a pseudo-terminal
  weft integration <sh> print integration for bash, zsh or fish
  weft history [clear]  list or clear the persistent command history
  weft sessions [clear] list or clear the session log
  weft workflow list   list saved workflows
  weft workflow run <name> [key=value ...]  run a saved workflow
 weft search <words> search commands you have run
 weft export [path] write the session log as Markdown
  weft agent check     validate the assistant configuration
  weft agent chat <p>  send one prompt over plain HTTP (streaming)
  weft theme           list built-in themes and the active one
  weft help             this message
  weft --version        version

Environment:
  SHELL                 shell started by the interactive terminal
  WEFT_DATA_DIR         override the directory for history and sessions
  WEFT_CONFIG           configuration file (default: data dir/config.toml)
  OPENAI_API_KEY        bearer token for the assistant (or WEFT_API_KEY)
  RUST_LOG              log filter for internal diagnostics"
    );
}
