#!/usr/bin/env bash
# A successful exit alone also happens when GTK forwards activation to another app.
set -euo pipefail
root=$(mktemp -d)
pid=
cleanup() {
  if [[ -n "$pid" ]]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" || true
  fi
  rm -rf "$root"
}
trap cleanup EXIT
export WEFT_DATA_DIR="$root/store" XDG_DATA_HOME="$root/data" WEFT_CONFIG="$root/config.toml"
export SHELL="$root/probe"
cat > "$SHELL" <<'PROBE'
#!/bin/sh
test -t 0 && test -t 1 || exit 1
printf '\033[48;2;0;255;0m Weft PTY ready \033[0m\n'
touch "$WEFT_DATA_DIR/ready"
exec /bin/sh
PROBE
chmod +x "$SHELL"
printf '[terminal]\nshell = "%s"\n' "$SHELL" > "$WEFT_CONFIG"
# Match a desktop launcher without a controlling terminal.
setsid "$@" &
pid=$!
for _ in {1..150}; do
  kill -0 "$pid" 2>/dev/null || break
  if [[ -f "$WEFT_DATA_DIR/ready" ]]; then
    # Read the actual WebView pixels. A blank window can still start a shell.
    if timeout 3 import -window Weft -depth 8 rgb:- | python3 -c '
import sys
frame = sys.stdin.buffer.read()
pixels = zip(frame[0::3], frame[1::3], frame[2::3])
sys.exit(sum(r < 50 and g > 200 and b < 50 for r, g, b in pixels) < 150)
'; then
      kill -0 "$pid"
      echo "Desktop rendered the PTY marker: $*"
      exit 0
    fi
  fi
  sleep 0.2
done
echo "Desktop failed to render the PTY marker: $*" >&2
exit 1
