# Weft Native 0.2.2

Weft is a native terminal workspace built with Rust, Iced, and WGPU.

This release reduces typing latency in the focused terminal and preserves the order of text, navigation keys, and shortcuts during fast input.

## Getting started

- Open a new tab with Ctrl+Shift+T. Use the Split menu to add a pane.
- Press Ctrl+Shift+Space at a shell prompt to filter command suggestions. Enter inserts a command for review. Tab uses the shell's own completion.
- Choose a font under Settings > Appearance > Text and cursor to preview operators and ligatures.
- Click the working directory to open Files. The editor supports UTF-8 files up to 2 MiB and 64 KiB per line.
- Enable session restoration in Settings > Appearance > Panes. A restored tab starts a fresh shell when opened.

## Running from source

From this directory, run `cargo run --release --locked`. For a portable Linux build keep the launcher and `weft-iced-bin` together. The launcher accepts `--opengl`.

See the [project README](../../README.md), [release notes](../../docs/releases/v0.2.2.md), and [Spanish desktop guide](README.es.md).
