#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../ui/iced"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$version"
test -x target/release/weft-iced
name="Weft-Native-$version-linux-$(uname -m)"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/$name/licenses"
install -m 755 target/release/weft-iced "$stage/$name/weft-iced-bin"
install -m 755 weft-iced "$stage/$name/weft-iced"
cp README.md ../../LICENSE "$stage/$name/"
cp icons/LICENSE "$stage/$name/licenses/lucide.txt"
cp vendor/cosmic-text/LICENSE-* "$stage/$name/licenses/"
cp ../public/heritage-themes-license.txt "$stage/$name/licenses/"
tar -czf "target/$name.tar.gz" -C "$stage" "$name"
tar -tzf "target/$name.tar.gz"
