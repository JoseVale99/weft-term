#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
exec python3 "$root/ui/iced/measure.py" "${1:-$root/ui/iced/target/release/weft-iced}"
