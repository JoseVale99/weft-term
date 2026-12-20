<p align="center">
  <img src="ui/iced/icons-app/128x128.png" width="112" height="112" alt="Weft logo">
</p>

<h1 align="center">Weft</h1>

<p align="center">
  A modern, Rust-powered terminal workspace.
  <br>
  Built with Rust, Iced, and WGPU.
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
  <img src="docs/screenshots/weft-desktop.png" width="100%" alt="Weft terminal, project files and code editor">
  <br>
  <sub>Weft · Terminal, files and code editor</sub>
</p>

Weft is an open-source terminal workspace for Linux, macOS, and Windows. It brings terminal sessions, project files, structured command history, and an optional AI assistant into a single desktop application.

Weft uses [Iced](https://github.com/iced-rs/iced) widgets and [WGPU](https://github.com/gfx-rs/wgpu) rendering. The terminal engine, shell sessions, and interface run in Rust without a WebView.

[Weft 1.0.0](https://github.com/JoseVale99/weft-term/releases/tag/v1.0.0) is the first 1.x stable release. Check for updates in **Settings** and install the latest stable version directly. See the [release notes](docs/releases/v1.0.0.md).

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Terminal</h3>
      <ul>
        <li>Rename, close, and reopen terminal tabs</li>
        <li>Split panes horizontally or vertically</li>
        <li>Resize panes by dragging their dividers</li>
        <li>Start new panes in the current working directory</li>
        <li>Switch directories, Git branches, and Node.js versions from the prompt</li>
        <li>Select, copy, and paste terminal text</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Command Blocks</h3>
      <ul>
        <li>Structured command history</li>
        <li>Exit codes and execution duration</li>
        <li>Working directory tracking</li>
        <li>Search terminal output and scrollback</li>
        <li>Copy commands from the block history</li>
        <li>Shell integration for Bash, Zsh, and Fish</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Workspace</h3>
      <ul>
        <li>Resizable file explorer with project search</li>
        <li>Built-in UTF-8 editor with multiple drafts</li>
        <li>Named workspaces and optional session restoration</li>
        <li>Horizontal and vertical tab layouts</li>
        <li>Configurable keyboard shortcuts</li>
        <li>Local Git changes alongside the terminal</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>AI Assistant</h3>
      <ul>
        <li>Dedicated chat view with multiline input</li>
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
        <li>Searchable theme gallery and RGB palette editor</li>
        <li>Configurable fonts and cursors</li>
        <li>Custom shell prompts</li>
        <li>File and folder icons in shell listings</li>
        <li>Tab orientation and close button placement</li>
        <li>Theme-aware buttons, selectors, and sliders</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Desktop Experience</h3>
      <ul>
        <li>Linux, Intel macOS, and Windows builds</li>
        <li>Rust-powered terminal engine</li>
        <li>Native Iced widgets and WGPU</li>
        <li>Window resizing from edges and corners</li>
        <li>Separate native workspace profile</li>
        <li>Portable desktop archives</li>
      </ul>
    </td>
  </tr>
</table>

---

## Screenshots

Press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd> to browse commands. Choose a font in Appearance to preview programming ligatures.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/weft-suggestions.png" width="100%" alt="Command suggestions in the terminal">
      <br>
      <sub>Command suggestions</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/weft-appearance.png" width="100%" alt="Font and cursor preferences">
      <br>
      <sub>FiraCode Nerd Font Mono · Ligature preview</sub>
    </td>
  </tr>
</table>

---

## Download & Install

Download [Weft 1.0.0](https://github.com/JoseVale99/weft-term/releases/tag/v1.0.0) for your operating system. The [release notes](docs/releases/v1.0.0.md) include direct links and upgrade details.

| Platform | Installers |
| --- | --- |
| Linux x86-64 | [RPM](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft-1.0.0-1.x86_64.rpm) · [DEB](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft_1.0.0_amd64.deb) · [AppImage](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft_1.0.0_amd64.AppImage) |
| Windows x64 | [Setup EXE](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft_1.0.0_x64-setup.exe) |
| macOS | [Apple silicon](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft_1.0.0_arm64.dmg) · [Intel](https://github.com/JoseVale99/weft-term/releases/download/v1.0.0/Weft_1.0.0_x86_64.dmg) |

### Linux

Install the x86-64 RPM or DEB with your distribution's package manager. Launch Weft from your application menu or run `weft-iced`. To use the standalone AppImage, run the following commands in your downloads folder.

```bash
chmod +x Weft_1.0.0_amd64.AppImage
./Weft_1.0.0_amd64.AppImage
```

### macOS

Choose the arm64 disk image for Apple silicon or the x86_64 image for Intel. Open the DMG, drag Weft to Applications in Finder, eject the disk image, and launch the installed copy. The application is ad hoc signed and has not been notarized. Verify the download before approving it in Privacy & Security. In a focused terminal, use Command+C to copy a selection and Command+V to paste. Control+C still interrupts the foreground command.

### Windows

Run the x64 setup executable to install Weft for your account. Open Weft Native from the Start menu. It starts PowerShell by default and loads your profile. The installer is unsigned.

### Updating Weft

Weft checks for a new stable release at startup and every six hours. Click the banner above the terminal or open **Settings** to check immediately, download the matching package and confirm installation. Weft verifies SHA-256 against GitHub and checks the size when available. Finish running commands first. Your saved settings and workspaces stay in your profile.

- **Upgrading from 0.2.x** · The refreshed installers from 0.2.7 through 0.2.10 update directly to the latest stable release. If Settings has no update control, [install the latest release](https://github.com/JoseVale99/weft-term/releases/latest) once over your current installation.
- **Windows** · Follow the setup wizard after Weft closes.
- **macOS** · Launch Weft.app from a writable Applications folder and reopen it after updating.
- **Linux** · Install curl. DEB and RPM upgrades request authorization with pkexec. AppImage updates replace the writable .AppImage in place. Restart Weft afterwards.

The website and GitHub list up to five stable releases, including the current version. Patch releases increment the last number (1.0.1), feature releases the middle number (1.1.0), and breaking changes the first number (2.0.0). You can skip intermediate versions.

### Integrity Verification

Download `SHA256SUMS` from the same release as your archive. Compare the matching entry with the SHA-256 digest from `sha256sum` on Linux, `shasum -a 256` on macOS, or `Get-FileHash` in PowerShell.

---

## Terminal Integration

Save **Settings > Appearance** to refresh open tabs and panes. The revised 1.0.0 installer refreshes idle integrated prompts without submitting input. If you are typing, running a command, or using a shell without a redraw handler, the next supported prompt picks up the saved options. Listing icons change on the next listing. Changing the startup shell restarts the focused pane only. Startup folders and session restoration apply on the next launch.

Weft extends traditional terminal sessions with structured command blocks, customizable prompts, and workspace-aware navigation.

### Completion and typography

At a shell prompt, press `Ctrl+Shift+Space` and type part of a command. Choose a suggestion to insert it without running it. Suggestions combine common commands with executable names from the current pane's command blocks. Tab continues to use your shell's completions.

Choose a font in **Settings > Appearance > Text and cursor**. The preview includes programming operators so you can check ligature support before saving. Copying a ligature preserves its original characters.

### Command Blocks

With Bash, Zsh, or Fish integration enabled, Weft groups commands with their output, working directory, exit code, and duration. Open **Blocks** to copy a command or press `Ctrl+Shift+F` to search terminal output and scrollback.

### Shell Customization

Open **Settings > Appearance > Customize terminal** to choose which details appear in the prompt. You can display the user, host, directory, Git branch, Node.js version, and time.

At an empty prompt, select a control in the focused pane to search for a directory, switch local branches with `git switch`, or choose an installed Node.js version. The Node.js selector requires NVM. In Bash and Zsh, switching versions affects the selected shell and preserves the default alias.

### Workspace Layout

Weft starts with one terminal by default. Double-click a tab to rename it. Closing the last tab leaves the window open. Use **Settings > Appearance > Tabs** to choose horizontal or vertical tabs and position the close button.

| Action | Default shortcut |
| :--- | :--- |
| Open a tab | `Ctrl+Shift+T` |
| Reopen the last closed tab | `Ctrl+Alt+Shift+T` |
| Split right or down | `Ctrl+Shift+→` or `Ctrl+Shift+↓` |
| Close the focused pane | `Ctrl+Alt+Shift+W` |
| Close the entire tab | `Ctrl+Shift+W` |
| Save a workspace | `Ctrl+Alt+Shift+S` |
| Toggle the file explorer | `Ctrl+Alt+Shift+E` |

Enable **Settings > Appearance > Panes > Restore tabs and panes at startup** to save up to 32 panes when the window closes. Weft restores tab names, working directories, splits, and focus. Each pane starts a fresh shell. Previous commands, running processes, and scrollback stay out of the saved layout.

Drag the divider to resize the **File Explorer**. Open UTF-8 files up to 2 MiB with lines up to 64 KiB, use **Back** to keep a draft in memory while browsing, and press `Ctrl+S` to save. The editor checks for changes on disk before replacing a file.

---

## AI Assistant

Open **Assistant** from the sidebar or press `Ctrl+Shift+A` to chat in the main workspace. Choose **Configure provider** to connect an OpenAI-compatible model. Press `Enter` to send or `Shift+Enter` to add a line.

Chat works without project tools. Enabling tools starts a new conversation and lets the provider request project files, Git status, recent commands, and terminal text. Proposed commands require your approval before they run in the original pane.

Open **AI usage** to review token counts and estimated costs when pricing is available. All terminal and file features work without an AI provider.

---

## Building from Source

### Requirements

- Stable Rust and Cargo
- Platform build tools and graphics drivers
- On Linux, the system libraries listed in the [native workflow](.github/workflows/native.yml)

The native desktop builds with Cargo. Node.js and npm are only needed for projects or benchmarks that use them.

### Clone the Repository

```bash
git clone https://github.com/JoseVale99/weft-term.git
cd weft-term
```

### Desktop Development

Run the native desktop from the repository root.

```bash
cargo run --release --locked --manifest-path ui/iced/Cargo.toml
```

Append a launch option after `--` to choose a startup layout or open settings.

| Option | Behavior |
| :--- | :--- |
| `--single` | Start one terminal and bypass session restoration |
| `--three` | Open the three-pane layout used in performance tests |
| `--settings` | Open the Appearance page |

### Windows Development

Run the same Cargo command in PowerShell. The release executable is `ui/iced/target/release/weft-iced.exe`.

### Build Desktop Packages

Build and package the portable Linux desktop from the repository root.

```bash
cargo build --release --locked --manifest-path ui/iced/Cargo.toml
bash scripts/package-native.sh
# RPM, DEB and AppImage require rpmbuild, dpkg-deb, curl and mksquashfs.
bash scripts/package-linux.sh
```

The archive is written to `ui/iced/target/`. The [release workflow](.github/workflows/release.yml) packages the Linux, macOS, and Windows builds after validation.

---

## Command-Line Interface

Weft also provides an optional standalone CLI, built separately from the desktop application.

```bash
cargo run -p weft --
```

Run a command with the CLI.

```bash
cargo run -p weft -- run 'git status'
```

List the available commands.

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
| `ui/iced` | Native window, terminal panes, editor, settings, and chat |
| `ui/iced/support` | Shell integration, theme catalog, file browsing, and agent support |

The terminal engine operates independently of the desktop interface.

The recorded PTY corpus provides reproducible validation of terminal parsing and rendering behavior.

### Technology Stack

| Layer | Technology |
| :--- | :--- |
| Core | Rust |
| Desktop interface | Iced |
| Rendering | WGPU |
| Terminal sessions | PTY and ConPTY |
| Build tooling | Cargo |

Read more in the [Architecture](docs/ARCHITECTURE.md) and
[Technology Stack](docs/STACK.md) documentation.

---

## Development & Testing

Run the Rust workspace tests.

```bash
cargo test
cargo xtask gate
```

Validate terminal parsing and rendering.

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

CI checks Linux, Windows, and macOS on Intel and Apple silicon. The Linux job launches the portable package with three PTYs under Xvfb.

[Continuous Integration](.github/workflows/ci.yml) ·
[Release Workflow](.github/workflows/release.yml)

---

## Documentation

| Resource | Description |
| :--- | :--- |
| [Native Desktop Guide](ui/iced/README.md) | Native settings, shortcuts, and Linux memory and CPU measurements (Spanish) |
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

Before submitting changes, run the Rust workspace and native desktop checks.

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
