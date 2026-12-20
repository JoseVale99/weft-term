# Weft Native 0.2.10

Weft is a native terminal workspace built with Rust, Iced, and WGPU.

On Windows, Weft starts PowerShell by default and loads your profile, so commands such as `ls`, colors, and custom prompts work as in Windows Terminal. Prompts such as Oh My Posh keep working after `cls` or `clear`, and **Save settings** writes appearance options to `config.toml`. The installer offers to launch Weft and create a desktop shortcut when setup finishes.

## Getting started

- Open a new tab with Ctrl+Shift+T. Use the Split menu to add a pane.
- Press Ctrl+Shift+Space at a shell prompt to filter command suggestions. Enter inserts a command for review. Tab uses the shell's own completion.
- Choose a font under Settings > Appearance > Text and cursor to preview operators and ligatures.
- Click the working directory to open Files. The editor supports UTF-8 files up to 2 MiB and 64 KiB per line.
- Enable session restoration in Settings > Appearance > Panes. A restored tab starts a fresh shell when opened.

## Running from source

From this directory, run `cargo run --release --locked`. For a portable Linux build keep the launcher and `weft-iced-bin` together. The launcher accepts `--opengl`.

See the [project README](../../README.md), [release notes](../../docs/releases/v0.2.10.md), and [Spanish desktop guide](README.es.md).
