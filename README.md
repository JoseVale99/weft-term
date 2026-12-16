<p align="center">
  <img src="ui/iced/icons-app/128x128.png" width="112" height="112" alt="Weft logo">
</p>

<h1 align="center">Weft</h1>

<p align="center">
  A modern, Rust-powered terminal workspace.
  <br>
  Built with Rust, Iced, and WGPU. No Electron.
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

The terminal engine, PTY sessions, persistence, and agent tools are powered by Rust. This branch runs the native Iced desktop. See the [native guide](ui/iced/README.md) for supported features, keyboard shortcuts and differences from the stable release.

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
        <li>Native Iced widgets and WGPU</li>
        <li>No bundled Chromium runtime</li>
        <li>Separate development and production profiles</li>
        <li>Native desktop installation packages</li>
      </ul>
    </td>
  </tr>
</table>

---

## Screenshots

The screenshots below show the stable 0.1.5 design reference.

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

The native preview is built by [CI](https://github.com/JoseVale99/weft-term/actions/workflows/ci.yml?query=branch%3Acodex%2Fnative-desktop).
On Linux, extract the archive and run `./weft-iced`. Try `./weft-iced --opengl` for compatible GPUs.
The preview uses a separate workspace profile. See the [native guide](ui/iced/README.md) before switching.

The [stable packages](https://github.com/JoseVale99/weft-term/releases/latest) still contain the previous desktop.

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

Install Rust stable and the platform build tools. Linux dependencies are listed in
[the native workflow](.github/workflows/native.yml).

```sh
git clone --branch codex/native-desktop https://github.com/JoseVale99/weft-term.git
cd weft-term
cargo run --release --locked --manifest-path ui/iced/Cargo.toml
```

To produce the portable Linux archive, run `bash scripts/package-native.sh` after building.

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
| `ui/iced` | Native terminal desktop |

The terminal engine operates independently of the desktop interface.

The recorded PTY corpus provides reproducible validation of terminal parsing and rendering behavior.

### Technology Stack

| Layer | Technology |
| :--- | :--- |
| Core | Rust |
| Desktop runtime | Iced |
| Frontend | Rust |
| Rendering | WGPU |
| Terminal sessions | PTY |
| Build tooling | Cargo |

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

Run the desktop checks from the repository root.

```sh
cd ui/iced
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
```

CI checks Linux, Intel macOS and Windows. The Linux job launches the portable package with three PTYs under Xvfb.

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
  <sub>Built with Rust, Iced, and WGPU.</sub>
</p>
