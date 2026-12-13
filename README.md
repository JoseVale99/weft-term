<p align="center">
  <img src="ui/src-tauri/icons/128x128.png" width="112" height="112" alt="Weft logo">
</p>

<h1 align="center">Weft</h1>

<p align="center">
  A modern, Rust-powered terminal workspace.
  <br>
  Built with Rust, Tauri, and Svelte. No Electron.
</p>

<p align="center">
  <a href="https://github.com/JoseVale99/weft-term/releases/latest">
    <img src="https://img.shields.io/github/v/release/JoseVale99/weft-term?style=flat-square&label=release" alt="Latest release">
  </a>
  <a href="https://github.com/JoseVale99/weft-term/releases">
    <img src="https://img.shields.io/github/downloads/JoseVale99/weft-term/total?style=flat-square&label=downloads" alt="Downloads">
  </a>
  <a href="https://github.com/JoseVale99/weft-term/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/JoseVale99/weft-term/ci.yml?style=flat-square&label=build" alt="Build status">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="License">
  </a>
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#download--install">Download</a> ·
  <a href="#building-from-source">Development</a> ·
  <a href="docs/USER_GUIDE.md">Documentation</a>
</p>

<p align="center">
  <img src="docs/screenshots/weft-desktop.png" width="100%" alt="Weft desktop workspace">
</p>

Weft is an open-source terminal workspace for Linux, macOS, and Windows. It brings terminal sessions, project files, structured command history, and an optional AI assistant into a single desktop application.

The terminal engine, PTY sessions, persistence, and agent tools are powered by Rust. The desktop interface is built with Svelte and Tauri, using the system WebView instead of a bundled browser runtime.

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Terminal</h3>
      <ul>
        <li>Multiple terminal tabs and resizable split panes</li>
        <li>Persistent workspaces</li>
        <li>Native shell sessions powered by Rust</li>
        <li>Mouse selection, copy, and paste</li>
        <li>Clickable URLs with Ctrl/Cmd-click</li>
        <li>Working directory inheritance when splitting panes</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Command Blocks</h3>
      <ul>
        <li>Structured command history</li>
        <li>Exit codes and execution duration</li>
        <li>Working directory tracking</li>
        <li>Search through previous commands</li>
        <li>Copy individual command outputs</li>
        <li>Shell integration for Bash, Zsh, and Fish</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Workspace</h3>
      <ul>
        <li>Integrated file explorer</li>
        <li>Built-in text editor</li>
        <li>Browse files alongside terminal sessions</li>
        <li>Horizontal and vertical tab layouts</li>
        <li>Configurable keyboard shortcuts</li>
        <li>Command palette accessible with <code>F1</code></li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>AI Assistant</h3>
      <ul>
        <li>Optional AI integration</li>
        <li>OpenAI-compatible providers</li>
        <li>Command approval before execution</li>
        <li>Integrated agent tools</li>
        <li>Token usage tracking</li>
        <li>Estimated usage costs</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Customization</h3>
      <ul>
        <li>Light, dark, and custom themes</li>
        <li>Configurable fonts and cursors</li>
        <li>Custom shell prompts</li>
        <li>File and folder icons in shell listings</li>
        <li>Configurable tab controls</li>
        <li>Desktop-aware window controls</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Desktop Experience</h3>
      <ul>
        <li>Linux, macOS, and Windows support</li>
        <li>Rust-powered terminal engine</li>
        <li>System WebView through Tauri</li>
        <li>No bundled Chromium runtime</li>
        <li>Separate development and production profiles</li>
        <li>Native desktop installation packages</li>
      </ul>
    </td>
  </tr>
</table>

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/weft-desktop.png" width="100%" alt="Weft Carbon theme">
      <br>
      <sub>Terminal workspace · Carbon</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/weft-appearance.png" width="100%" alt="Weft Paper theme">
      <br>
      <sub>Appearance settings · Paper</sub>
    </td>
  </tr>
</table>

---

## Download & Install

Download the latest stable version from the
[GitHub Releases](https://github.com/JoseVale99/weft-term/releases/latest) page.

| Platform | Package | Notes |
| :--- | :--- | :--- |
| Windows x64 | `-setup.exe` | Standard NSIS installer |
| Windows x64 | `.msi` | Managed deployments |
| Linux x86-64 | `.AppImage` | Portable, no installation required |
| Linux (Debian / Ubuntu) | `.deb` | Debian-based distributions |
| Linux (Fedora / RHEL) | `.rpm` | RPM-based distributions |
| macOS | `.dmg` | Universal build for Intel and Apple silicon |

### Linux

**Debian / Ubuntu**

```bash
sudo apt install ./Weft_*_amd64.deb
```

**Fedora / RHEL**

```bash
sudo dnf install ./Weft-*.rpm
```

**AppImage**

```bash
chmod +x Weft_*_amd64.AppImage
./Weft_*_amd64.AppImage
```

If FUSE is unavailable:

```bash
./Weft_*_amd64.AppImage --appimage-extract-and-run
```

### macOS

Open the downloaded DMG and drag Weft into the Applications folder.

### Windows

Run the setup executable and follow the installation instructions. Use the MSI package for managed deployments.

### Integrity Verification

All release artifacts include SHA-256 checksums.

Download `SHA256SUMS` from the corresponding release and verify the downloaded files.

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

See the [latest release notes](https://github.com/JoseVale99/weft-term/releases/latest) for platform-specific verification instructions.

---

## Terminal Integration

Weft extends traditional terminal sessions with structured command blocks, customizable prompts, and workspace-aware navigation.

### Command Blocks

With shell integration enabled, each executed command includes:

- Command output
- Working directory
- Exit code
- Execution duration

Command history can be searched and individual outputs can be copied directly from the workspace.

### Shell Customization

Navigate to **Settings > Appearance > Terminal customization** to configure:

- System or Weft shell prompt
- Prompt information and input symbol
- File and directory icons
- Interactive directory listings with `ls`, `ls -la`, and `ll`

Prompt customization supports Bash, Zsh, Fish, and PowerShell.

On Windows, Weft uses PowerShell for these features when no explicit shell is configured.

### Workspace Layout

Navigate to **Settings > Appearance > Tabs** to configure horizontal or vertical tabs and customize the position of tab controls.

See the [User Guide](docs/USER_GUIDE.md) for additional configuration options.

---

## AI Assistant

Weft includes an optional AI assistant that integrates directly with the terminal workspace.

Connect an OpenAI-compatible provider to use the assistant with your preferred model.

Proposed commands require explicit user approval before execution. Token consumption and estimated costs are available within the application.

The assistant is optional. Terminal sessions, file management, and workspace functionality remain available without an AI provider.

---

## Building from Source

### Requirements

- Rust stable
- Node.js 22
- npm
- Platform-specific Tauri dependencies
- System WebView development libraries

Platform dependencies and build requirements are documented in the
[Desktop CI workflow](.github/workflows/ci.yml).

### Clone the Repository

```bash
git clone https://github.com/JoseVale99/weft-term.git
cd weft-term
```

### Desktop Development

```bash
cd ui
npm ci
npm run desktop -- dev
```

Tauri starts the Vite development server on port `1420`.

Frontend changes are reflected through hot reload. Changes to Rust components may restart the desktop application and close active terminal sessions.

### Windows Development

Windows requires a compatible Rust linker and the WebView2 Runtime.

If the PowerShell execution policy prevents `npm.ps1` from running, use `npm.cmd`.

From the repository root:

```powershell
npm.cmd --prefix ui ci

$crates = (Resolve-Path -LiteralPath .\crates).Path

npm.cmd --prefix ui run desktop -- dev --additional-watch-folders "$crates"
```

If Cargo reports `os error 32` while the desktop application is running, use a separate target directory for testing:

```powershell
cargo test --locked --manifest-path ui/src-tauri/Cargo.toml --target-dir target/desktop-tests
```

By default, Windows terminal sessions use `COMSPEC`, typically `cmd.exe`.

Prompt customization and listing icons select Windows PowerShell unless a different shell is explicitly configured under `[terminal]`.

### Build Desktop Packages

```bash
npm --prefix ui run desktop -- build
```

The Tauri bundler generates installation packages for the target platform.

Development builds use a separate application ID and data directory to keep installed application settings and command history isolated.

The default data directory can be overridden through `WEFT_DATA_DIR`.

---

## Command-Line Interface

Weft also provides an optional standalone CLI, built separately from the desktop application.

```bash
cargo run -p weft --
```

Execute a command:

```bash
cargo run -p weft -- run 'git status'
```

Display available commands:

```bash
cargo run -p weft -- help
```

See the [User Guide](docs/USER_GUIDE.md) for CLI usage and shell integration.

---

## Architecture

Weft separates terminal functionality from the desktop presentation layer through a modular Rust workspace.

| Component | Responsibility |
| :--- | :--- |
| `weft-term` | Terminal engine, PTY sessions, parsing, and rendering data |
| `weft-config` | Application configuration and preferences |
| `weft-store` | Persistence and command history |
| `weft-agent` | AI integration and agent tools |
| `weft` | Standalone command-line interface |
| `ui` | Svelte desktop interface and Tauri integration |

The terminal engine operates independently of the desktop interface, while Tauri connects the frontend to the Rust workspace.

The recorded PTY corpus provides reproducible validation of terminal parsing and rendering behavior.

### Technology Stack

| Layer | Technology |
| :--- | :--- |
| Core | Rust |
| Desktop runtime | Tauri |
| Frontend | Svelte |
| Rendering | System WebView |
| Terminal sessions | PTY |
| Build tooling | Cargo and npm |

Read more in the [Architecture](docs/ARCHITECTURE.md) and
[Technology Stack](docs/STACK.md) documentation.

---

## Development & Testing

Run the Rust workspace tests:

```bash
cargo test
cargo xtask gate
```

Validate terminal parsing and rendering:

```bash
cargo xtask parity
```

Run frontend checks:

```bash
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
```

Run desktop integration tests:

```bash
cargo test --manifest-path ui/src-tauri/Cargo.toml
```

The CI pipeline validates the application across Linux, macOS, and Windows.

The release workflow also verifies PTY startup and visible shell output on Fedora before publishing Linux packages.

[Continuous Integration](.github/workflows/ci.yml) ·
[Release Workflow](.github/workflows/release.yml)

---

## Documentation

| Resource | Description |
| :--- | :--- |
| [User Guide](docs/USER_GUIDE.md) | Application usage, shell integration, and CLI |
| [Architecture](docs/ARCHITECTURE.md) | Internal architecture and component design |
| [Technology Stack](docs/STACK.md) | Technologies and implementation details |
| [Release Notes](https://github.com/JoseVale99/weft-term/releases) | Releases, improvements, and bug fixes |

---

## Contributing

Contributions, bug reports, and feature suggestions are welcome.

- [Report an issue](https://github.com/JoseVale99/weft-term/issues)
- [Suggest a feature](https://github.com/JoseVale99/weft-term/issues/new)
- [Submit a pull request](https://github.com/JoseVale99/weft-term/pulls)

Before submitting changes, run the relevant Rust and frontend validation checks.

---

## Star History

<p align="center">
  <a href="https://www.star-history.com/#JoseVale99/weft-term&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=JoseVale99/weft-term&type=Date&theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=JoseVale99/weft-term&type=Date">
      <img src="https://api.star-history.com/svg?repos=JoseVale99/weft-term&type=Date" alt="Weft Star History" width="100%">
    </picture>
  </a>
</p>

---

## License

Weft is an independent, open-source project distributed under the
[MIT License](LICENSE).

<p align="center">
  <sub>Built with Rust, Tauri, and Svelte.</sub>
</p>
