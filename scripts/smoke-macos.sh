#!/usr/bin/env bash
set -eu
mount="${RUNNER_TEMP:?}/weft-volume"

detach() {
    local attempt status
    # macOS can briefly retain the volume after the desktop exits.
    for attempt in 1 2 3 4 5; do
        hdiutil detach "$mount" && return 0
        status=$?
        if (( status != 16 || attempt == 5 )); then return "$status"; fi
        sleep "$attempt"
    done
}

hdiutil attach -readonly -nobrowse -mountpoint "$mount" "${1:?Expected a DMG}"
trap 'detach || exit $?' EXIT
python3 "$(dirname "$0")/smoke-native.py" "$mount/Weft.app/Contents/MacOS/weft-iced"
