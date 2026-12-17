#!/usr/bin/env bash
# Collect only the packages that CI actually launched.
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ui/iced/Cargo.toml | head -1)
src=${1:-packages}
out=${2:-dist}
mkdir "$out"
for file in "Weft-$version-1.x86_64.rpm" "Weft_${version}_amd64.deb" "Weft_${version}_amd64.AppImage"; do
    cp "$src/weft-native-linux/$file" "$out/"
done
cp "$src/weft-native-windows-latest/ui/iced/target/Weft_${version}_x64-setup.exe" "$out/"
cp "$src/weft-native-macos-26-intel/ui/iced/target/Weft_${version}_x86_64.dmg" "$out/"
cp "$src/weft-native-macos-26/ui/iced/target/Weft_${version}_arm64.dmg" "$out/"
cd "$out"
chmod 755 ./*.AppImage
sha256sum Weft* > SHA256SUMS
sha256sum --check SHA256SUMS
