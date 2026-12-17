#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ui/iced/Cargo.toml | head -1)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
app="$stage/Weft.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
install -m755 ui/iced/target/release/weft-iced "$app/MacOS/weft-iced"
cp ui/iced/icons-app/icon.icns LICENSE README.md ui/iced/vendor/cosmic-text/LICENSE-* ui/iced/support/heritage-themes-license.txt "$app/Resources/"
cp ui/iced/icons/LICENSE "$app/Resources/lucide.txt"
cat >"$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.weft.iced</string>
<key>CFBundleName</key><string>Weft</string>
<key>CFBundleExecutable</key><string>weft-iced</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Info.plist"
codesign --force --sign - "$stage/Weft.app"
codesign --verify --strict "$stage/Weft.app"
ln -s /Applications "$stage/Applications"
image="ui/iced/target/Weft_${version}_$(uname -m).dmg"
hdiutil create -volname Weft -srcfolder "$stage" -format UDZO -ov "$image"
hdiutil verify "$image"
