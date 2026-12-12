#!/usr/bin/env bash
# Installs a per-user desktop entry so dev builds of the window get the
# Weft icon in the taskbar and the app switcher.
#
# On Wayland/KDE the window's app_id is the binary name (`weft-desktop`),
# because tao never associates the window with the GtkApplication. The
# desktop entry below matches that id by file name and StartupWMClass,
# which is why the icon works in dev. Installed packages (deb, AppImage)
# ship their own `weft.desktop`, so they do not need this.
#
# Usage: scripts/dev-desktop.sh [--icon PATH]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
exec_bin="$root/ui/src-tauri/target/debug/weft-desktop"
icon=""
xdg="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$xdg/applications/weft-desktop.desktop"
mode=644

while [ $# -gt 0 ]; do
  case "$1" in
    --icon) icon="$2"; shift 2 ;;
    --icon=*) icon="${1#*=}"; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$icon" ]; then
  for candidate in \
    "$root/ui/src-tauri/icons/128x128@2x.png" \
    "$root/ui/src-tauri/icons/128x128.png" \
    "$root/ui/src-tauri/icons/icon.png"; do
    if [ -f "$candidate" ]; then icon="$candidate"; break; fi
  done
fi
if [ -z "$icon" ] || [ ! -f "$icon" ]; then
  echo "no icon found; pass one with --icon PATH" >&2
  exit 1
fi

if [ ! -f "$exec_bin" ]; then
  echo "dev binary not built yet: $exec_bin" >&2
  echo "run the app once (npm run desktop dev) and retry" >&2
  exit 1
fi

mkdir -p "$(dirname "$entry")"
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Weft (dev)
Comment=Weft terminal - development build
Exec=$exec_bin
Terminal=false
Categories=System;TerminalEmulator;
Icon=$icon
StartupWMClass=weft-desktop
EOF
chmod "$mode" "$entry"

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$entry"
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 --noincremental >/dev/null
fi

echo "installed: $entry"
echo "close any open Weft dev window and relaunch for the icon to show."
