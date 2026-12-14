#!/bin/sh
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat >"$tmp/opencode" <<'PROBE'
#!/bin/sh
set -eu
test "$BUN_JSC_useJIT" = false
test "$#" = 2
test "$1" = "a path with spaces"
test "$2" = "--help"
test "$PWD" = "$EXPECTED_DIR"
exit 37
PROBE
chmod +x "$tmp/opencode"
export BUN_JSC_useJIT=true
status=0
EXPECTED_DIR="$PWD" PATH="$tmp:$PATH" "$root/opencode-low-memory" "a path with spaces" --help || status=$?
test "$status" = 37
test "$BUN_JSC_useJIT" = true
