# Weft

A native terminal with agents, written in Rust. Blocks, a real input editor and
an agent that works with what is on your screen, without a browser engine
underneath.

Weft is an independent project inspired by the Warp product experience. It is
not affiliated with Warp, and it contains no Warp code, assets or trademarks.

## Status

First release candidate: a working terminal on Linux, macOS and Windows
(block shell). Version `0.1.0`.

| Area | State |
| --- | --- |
| Escape-sequence interpreter (CSI, OSC, DCS) | Implemented, covered by tests |
| Screen grid, scrollback, alternate screen, SGR | Implemented, covered by tests |
| PTY session driver (Linux, macOS) | Implemented, end-to-end test |
| Block model from OSC 133/633 and OSC 7 | Implemented, covered by tests |
| Full-screen front-end with status bar | Implemented (Unix) |
| Block shell front-end | Implemented (all platforms) |
| Shell integration scripts (bash, zsh, fish) | Implemented, loadable today |
| Desktop window (Tauri, Svelte, Tailwind) | Implemented; CI runs npm checks and the desktop tests on all three OS |
| GPU window (winit, wgpu, glyphon) | Implemented, falls back to the TUI |
| Input editor (undo/redo, IME, completion) | Implemented, covered by tests |
| Agent panel with approval and cancellation | Implemented (GPU and TUI) |
| Local database (`redb`), search and export | Implemented, covered by tests |
| Release artifacts (tarball, deb, dmg, msi) | Implemented; CI builds them per tag |

## Try it

```sh
cargo build
./target/debug/weft # GPU window, or the TUI when there is no display
./target/debug/weft tui # force the full-screen TUI
./target/debug/weft gpu # force the GPU window
./target/debug/weft run 'git log'   # run one command, report its block
./target/debug/weft shell           # block shell without a PTY
./target/debug/weft integration bash >> ~/.bashrc
```

The interactive front-end runs your `$SHELL` on a real pseudo-terminal, renders
the screen with the GPU window (or the ANSI renderer when no display is
reachable) and shows a
status bar with the working directory, the state of the current block and the
exit code of the last command.

Both front-ends share the same state: tabs, split panes, the `F1` palette,
mouse selection and copy/paste (`Ctrl+Shift+C` / `Ctrl+Shift+V`). The GPU one
adds window shortcuts: `Ctrl+Shift+D` splits down, `Ctrl+Shift+E` splits right,
`Ctrl+Shift+T` opens a tab and `Ctrl+Shift+W` closes the pane.

## What Weft is

A terminal where a command is a first-class object. Each prompt, the command and
its output form a block: it has an exit code, a working directory, a duration,
and can be collapsed, searched, copied or handed to an agent.

The terminal behavior comes from the shell, not from guessing. Weft speaks the
same semantic-prompt protocol used by iTerm2 and VS Code (OSC 133), so blocks
are exact with `vim`, `tmux`, multiline commands and `ssh`. When the shell does
not report a boundary, Weft says so instead of inventing one.

The command-line front-ends are Rust. The desktop window runs the interface in
the system WebView with JavaScript for the UI only; the terminal engine, PTY
driver and persistence stay in Rust. The only other non-Rust code in a user
session is the shell integration script the user sources in their own shell.

## Desktop window (Tauri + Svelte + Tailwind)

The desktop front-end lives in `ui/`:

```sh
cd ui
npm ci        # install the frontend toolchain (Node, npm)
npm run check # svelte-check and TypeScript
npm test      # key, paste and selection tests
npm run build # build the Vite assets into ui/dist
npm run desktop -- dev # run the Tauri window against Vite
```

The Tauri host is `ui/src-tauri`. It exposes typed Rust commands for terminal
sessions and exposes the UI through IPC; the Svelte side renders the terminal
snapshot and sends input and resize requests. The UI supports workspaces
(saved tab groups with names), themes from `ui/src/lib/themes.json` (Carbon,
Midnight, Forest, Paper and more, dark and light), and the appearance view to
pick a theme, adjust the terminal font size and save the choice in
`weft-config`. CI checks the frontend (`npm run check`, `npm test`, `npm run
build`) and the desktop host (format, Clippy, tests, build) on Linux, macOS and
Windows. Building the host also needs the WebView/GTK system libraries on Linux.

## Principles

- Native rendering. A text grid owned by the application, not a DOM, drawn by
  a GPU front-end (`winit`/`wgpu`/`glyphon`) with a full-screen TUI fallback.
- Deterministic core. Parsing and block logic are pure, replayable and tested
  against recorded sessions.
- Honest degradation. Missing shell integration is a visible state, not a silent
  bug.
- Agent with approval. The agent proposes commands; execution requires an
  explicit action from the user.
- Offline first. Without a configured provider, the terminal works normally.

## How it works

```
keys -> PTY master -> shell -> PTY -> escape interpreter -> grid -> frame
                                 \-> OSC 133/633 -> block model -> status bar
```

The escape interpreter is an incremental state machine. It can be fed arbitrary
chunks, answers device status and attribute queries the way xterm does, and
ignores what it does not understand. The block model is driven only by the
shell's semantic markers, never by guessing prompt boundaries.

## Feature set for v0.1

| Feature | Scope |
| --- | --- |
| Terminal | VT/ANSI, true color, scrollback, selection, search, resize, mouse |
| Blocks | Exit code, duration, collapse, navigation, copy command or output |
| Input | Multiline editor, history search, completion, bracketed paste, IME |
| Shell | bash, zsh, fish integration with install and rollback |
| Window | Tabs, splits, pane zoom, command palette, themes, keybindings |
| Workflows | Parameterized saved commands with validation |
| Agent | OpenAI-compatible providers, streaming, tools, approval gate |
| Storage | Local history and sessions in an embedded database |
| Platforms | Linux, macOS and Windows |

## Architecture

```
crates/weft         application: front-ends, renderer, input
crates/weft-term    PTY sessions, VT grid, scrollback, block model
crates/weft-config  configuration, themes, workflows and keys
crates/weft-store   redb database: history, sessions, blocks, workflows
crates/weft-agent   conversation, providers, tools, approval gate
ui/                 desktop window: Tauri host, Svelte and Tailwind UI
shell/              bash, zsh and fish integration
docs/               architecture and stack
```

`weft-term` has no UI dependencies. The UI depends on it, never the reverse.
The full design is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Building

Requirements:

- Rust stable (edition 2024, MSRV 1.88)
- Linux and macOS: a C toolchain is not needed; the terminal engine talks to
  POSIX directly
- Windows: MSVC toolchain for the block shell
- Linux: X11 or Wayland and a Vulkan/GL driver for the GPU window (the TUI
  needs none)
- Desktop window: Node and npm for the UI, and the WebKitGTK system libraries
  on Linux (see `docs/DESKTOP-PHASES.md`)

The build fetches crates from crates.io once; after that it works offline:

```sh
cargo build
cargo test # engine, block model, front-end state and a real PTY
cargo xtask gate # format, clippy -D warnings, tests and parity
cargo xtask record # re-record crates/weft-term/tests/corpus from this host
```

The desktop window also has a frontend toolchain (Node and npm) and the
system WebView libraries for Tauri. Its checks are:

```sh
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
```

The recorded PTY corpus under `crates/weft-term/tests/corpus` is the executable
specification of the terminal: each file stores the exact bytes a program wrote
and the grid and blocks the engine must produce from them. `cargo xtask parity`
replays it headless, so a parser, grid or block regression is a text diff, not a
visual review. Recordings are portable; regenerate them only on purpose and
review the diff like code.

The GPU window uses `winit`, `wgpu` and `glyphon`. Their versions are resolved
by a script instead of being guessed in the manifest:

```sh
./scripts/bootstrap-deps.sh
```

## Platform support

| Platform | Full-screen terminal | PTY | Status |
| --- | --- | --- | --- |
| Linux (Wayland, X11) | ANSI front-end | `posix_openpt` | Working |
| macOS (11+) | ANSI front-end | `posix_openpt` | Working |
| Windows (10+) | Block shell | ConPTY | Block shell working, full-screen pending |

Platform-specific behavior (IME, modifier keys, clipboard, credential storage)
is isolated behind small modules so no platform leaks into the core. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Packaging a release

```sh
cargo xtask package          # dist/ with what this host can build
cargo xtask package --strict # fail when a platform installer tool is missing
```

The portable `tar.gz` (binary, licence, user guide, shell integration) is built
everywhere. On top of it the host adds its own installer with native tools: a
`deb` through `dpkg-deb` and an AppImage through `appimagetool` on Linux, a
`dmg` with a universal `lipo` binary on macOS, and an `msi` through WiX on
Windows. Every artifact lands in `SHA256SUMS`, and `WEFT_SIGNING_KEY` makes
`minisign` sign them. The release workflow builds the same three hosts on every
`v*` tag and publishes the files.

## Documentation

- [User guide](docs/USER_GUIDE.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Rust stack and rationale](docs/STACK.md)

## License

MIT. See [LICENSE](LICENSE).

Warp is a trademark of Warp Technologies, Inc. Weft is not affiliated with,
endorsed by, or derived from Warp.
