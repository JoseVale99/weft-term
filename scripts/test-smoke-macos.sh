#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
export RUNNER_TEMP
RUNNER_TEMP=$(mktemp -d)
trap 'rm -rf "$RUNNER_TEMP"' EXIT

hdiutil() {
    if [[ $1 == attach ]]; then return 0; fi
    [[ $1 == detach && $2 == "$RUNNER_TEMP/weft-volume" ]] || return 1
    echo detach >> "$RUNNER_TEMP/calls"
    if (( $(wc -l < "$RUNNER_TEMP/calls") <= busy )); then return 16; fi
}
sleep() { :; }
python3() { return "$render"; }
export -f hdiutil sleep python3

check() {
    export busy=$1 render=$2
    : > "$RUNNER_TEMP/calls"
    status=0
    bash smoke-macos.sh test.dmg || status=$?
    [[ $status == "$3" && $(wc -l < "$RUNNER_TEMP/calls") -eq $4 ]]
}

check 2 0 0 3
check 9 0 16 5
check 1 7 7 2
check 0 0 0 1
