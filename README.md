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

### Terminal and files

- Arrange terminals in tabs and resizable splits. Save a workspace to come back
  to it later.
- Copy and paste with the mouse. Ctrl/Cmd-click a printed URL to open it in
  your browser.
- Browse the active terminal’s working directory and edit text files beside
  the shell.

### Command blocks and assistant

- Find past commands, check how they exited, and copy their output. Command
  blocks use shell integration for bash, zsh, and fish.
- Connect an OpenAI-compatible provider if you want an assistant in the
  workspace. You approve proposed commands before they run. Weft also shows
  token usage and estimated costs.

### Appearance

- Choose a light or dark theme, or make your own. Change the font, cursor, and
  keyboard shortcuts in Settings.
- The title bar follows the button layout of supported desktops.

In **Settings → Appearance → Terminal customization**, choose your system
shell prompt or the Weft prompt. Choose which details Weft displays and set
its input symbol. You can also turn on file and folder icons for interactive
`ls`, `ls -la`, and `ll`. Save your changes and open a new terminal. Bash,
Zsh, Fish, and PowerShell are supported. On Windows, Weft uses PowerShell
for these features when no specific shell is configured.

Under **Settings → Appearance → Tabs**, use the sidebar for vertical tabs or move the close button to the left of each tab.

## Screenshots

Both screenshots were taken on Linux using a sample project. The first shows
the terminal and editor in Carbon. Below is the theme gallery in Paper.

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
