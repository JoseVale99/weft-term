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
printf 'Weft PTY ready\n'
touch "$WEFT_DATA_DIR/ready"
exec /bin/sh
PROBE
chmod +x "$SHELL"
printf '[terminal]\nshell = "%s"\n' "$SHELL" > "$WEFT_CONFIG"
"$@" &
pid=$!
for _ in {1..150}; do
  kill -0 "$pid" 2>/dev/null || break
  if [[ -f "$WEFT_DATA_DIR/ready" ]]; then
    sleep 1
    kill -0 "$pid"
    echo "Desktop opened a PTY: $*"
    exit 0
  fi
  sleep 0.2
done
echo "Desktop failed to open a PTY: $*" >&2
exit 1
