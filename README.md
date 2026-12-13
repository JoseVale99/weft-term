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

[Download Weft for Linux, macOS, or Windows](https://github.com/JoseVale99/weft-term/releases/latest) · [v0.1.3 release notes](docs/releases/v0.1.3.md)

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

#### Windows 11 development

Use Node.js 22, Rust stable, a matching Windows linker and the WebView2
Runtime. In PowerShell, use `npm.cmd` if the execution policy blocks `npm.ps1`.
From the repository root, install the UI dependencies once and start Tauri.

```powershell
npm.cmd --prefix ui ci
$crates = (Resolve-Path -LiteralPath .\crates).Path
npm.cmd --prefix ui run desktop -- dev --additional-watch-folders "$crates"
```

Tauri starts Vite on port 1420. Stop any separate Vite preview for this
checkout first. Saving a CSS change updates the window in place. Editing
Rust can restart the app and close running shells.

By default, new Windows terminals use `COMSPEC` (usually `cmd.exe`).
Enabling prompt customization or listing icons selects Windows PowerShell
unless you set `shell` under `[terminal]` in your config. After changing
directories in CMD or PowerShell, split the pane to open a shell in the
same directory.

If Cargo reports `os error 32` while the app is running, use a separate
build directory for desktop tests from the repository root.

```powershell
cargo test --locked --manifest-path ui/src-tauri/Cargo.toml --target-dir target/desktop-tests
```

### Optional CLI

Build the CLI separately with Cargo. Desktop installers include the Tauri app.

```sh
cargo run -p weft --                  # Block shell
cargo run -p weft -- run 'git status'
cargo run -p weft -- help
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

### Package the desktop app

```sh
npm --prefix ui run desktop -- build
```

Development uses a separate application ID and a `dev` data subdirectory.
An explicit `WEFT_DATA_DIR` overrides the default. Close older development
builds before launching the installed app for the first time.

On Fedora, install the RPM with `sudo dnf install ./Weft-*.rpm`.
If FUSE is unavailable, run the executable AppImage with
`--appimage-extract-and-run`. The release workflow tests PTY startup
on Fedora before publishing. Manual runs only build and test the bundles.

[Release workflow](.github/workflows/release.yml)

## License

Weft is an independent project distributed under the [MIT license](LICENSE).
