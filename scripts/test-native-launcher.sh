#!/usr/bin/env bash
# Check launcher environment and argument forwarding without opening a display.
set -euo pipefail
cd "$(dirname "$0")/../ui/iced"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
install -m755 weft-iced "$stage/weft-iced"
cat > "$stage/weft-iced-bin" <<'PROBE'
#!/bin/sh
set -eu
test "${WGPU_POWER_PREF-unset}" = "$EXPECT_POWER"
test "${WGPU_BACKEND-unset}" = "$EXPECT_BACKEND"
test "$#" = 2
test "$1" = "--single"
test "$2" = "two words"
PROBE
chmod +x "$stage/weft-iced-bin"
unset WGPU_POWER_PREF WGPU_BACKEND
export EXPECT_POWER=unset EXPECT_BACKEND=unset
"$stage/weft-iced" --single "two words"
EXPECT_POWER=low WGPU_POWER_PREF=low EXPECT_BACKEND=vulkan WGPU_BACKEND=vulkan \
  "$stage/weft-iced" --single "two words"
EXPECT_POWER=high WGPU_POWER_PREF=high EXPECT_BACKEND=gl WGPU_BACKEND=vulkan \
  "$stage/weft-iced" --opengl --single "two words"
