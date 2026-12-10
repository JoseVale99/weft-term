<p align="center">
  <img src="ui/src-tauri/icons/128x128.png" width="88" height="88" alt="">
</p>

<h1 align="center">Weft</h1>

<p align="center">
  A Rust-powered terminal workspace for Linux, macOS, and Windows.
</p>

<p align="center">
  <a href="#run-weft">Run Weft</a> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#development">Development</a>
</p>

![Weft desktop on Linux with two stacked terminals, a file explorer, and an open TOML file](docs/screenshots/weft-desktop.png)

Weft brings terminal sessions, project files, command history, and an optional
AI assistant into one workspace. The desktop interface uses Tauri, Svelte,
and the system WebView. Rust handles the terminal engine, PTY sessions, storage,
and agent tools.

## Features

- **Terminal workspace** — Open, rename, pin, and reorder tabs. Resize splits,
  save a workspace, or restore a recently closed tab. Copy and paste with the
  mouse or open a printed web address with Ctrl/Cmd-click.
- **Files and editor** — Follow the active terminal’s working directory, browse
  and search project files, and edit text in a resizable panel next to the shell.
- **Command blocks** — Search commands and output, inspect exit status, and
  copy either the command or its output. Blocks use semantic markers from the
  shell integration for bash, zsh, and fish.
- **Appearance and shortcuts** — Apply light, dark, and custom themes across
  the app. Adjust fonts, cursor style, and keyboard shortcuts. The integrated
  title bar respects supported desktop button layouts.
- **Assistant and usage** — Connect an OpenAI-compatible provider for streamed
  responses and workspace-aware tools. Proposed commands require approval.
  Review token usage and estimated costs from the app.

## Screenshots

The desktop above shows a Git workspace with stacked terminals and the file
editor. The capture below shows the Appearance page with the Paper theme
applied to the entire window. Both are from the current Linux desktop build
using a sample project.

![Weft Appearance settings in the Paper theme with the theme gallery and right-hand settings navigation](docs/screenshots/weft-appearance.png)

## Run Weft

### Desktop app

From the repository root, run the Tauri desktop app with Rust stable, Node.js 22,
and the platform’s WebView development libraries. The desktop CI workflow
lists the Linux packages and runs the checks on Linux, macOS, and Windows.
[Desktop CI](.github/workflows/ci.yml)

```sh
cd ui
npm ci
npm run desktop -- dev
```

### CLI, GPU window, and TUI

The Rust workspace also provides the `weft` binary.

```sh
cargo run -p weft --          # GPU window when a display is available
cargo run -p weft -- tui      # Full-screen terminal UI on Unix
cargo run -p weft -- shell    # Command-block shell
cargo run -p weft -- run 'git status'
```

See the [user guide](docs/USER_GUIDE.md) for shell integration and CLI usage.

## Development

```sh
cargo test
cargo xtask gate
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
cargo test --manifest-path ui/src-tauri/Cargo.toml
```

The Rust workspace separates the UI-independent terminal engine
(`weft-term`), configuration (`weft-config`), persistence (`weft-store`),
and agent (`weft-agent`). The recorded PTY corpus provides a reproducible check
for terminal parsing and rendering data through `cargo xtask parity`.
[Architecture](docs/ARCHITECTURE.md) · [Stack](docs/STACK.md)

### Package the Rust binary

```sh
cargo xtask package
cargo xtask package --strict
```

The release workflow packages the Rust `weft` binary and shell integration.
Available formats depend on the host’s packaging tools. The screenshots
above show the Tauri desktop build started from `ui/`.
[Release workflow](.github/workflows/release.yml)

## License

Weft is an independent project distributed under the [MIT license](LICENSE).
