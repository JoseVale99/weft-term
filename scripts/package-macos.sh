#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ui/iced/Cargo.toml | head -1)
stage=$(mktemp -d)
cleanup() {
    if [[ -n ${keychain:-} ]]; then
        security delete-keychain "$keychain"
        rm -rf -- "$credentials"
    fi
    rm -rf -- "$stage"
}
trap cleanup EXIT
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
if [[ ${1:-} == --sign ]]; then
    : "${MAC_P12_BASE64:?}" "${MAC_P12_PASSWORD:?}" "${APPLE_TEAM_ID:?}" "${APPLE_ID:?}" "${APPLE_PASSWORD:?}"
    # Only stage is copied into the DMG. Keep all keys outside it.
    credentials=$(mktemp -d)
    keychain="$credentials/signing.keychain-db"
    password=$(openssl rand -hex 32)
    security create-keychain -p "$password" "$keychain"
    security unlock-keychain -p "$password" "$keychain"
    printf '%s' "$MAC_P12_BASE64" | base64 -D > "$credentials/signing.p12"
    security import "$credentials/signing.p12" -k "$keychain" -P "$MAC_P12_PASSWORD" -T /usr/bin/codesign
    security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain"
    identity=$(security find-identity -v -p codesigning "$keychain" |
        awk -v team="($APPLE_TEAM_ID)" '/"Developer ID Application:/ && index($0, team) {print $2}')
    [[ $identity =~ ^[A-Fa-f0-9]{40}$ ]] || { echo "Expected one Developer ID Application identity for this team" >&2; exit 1; }
    codesign --force --keychain "$keychain" --sign "$identity" --timestamp --options runtime "$stage/Weft.app"
else
    codesign --force --sign - "$stage/Weft.app"
fi
codesign --verify --strict "$stage/Weft.app"
ln -s /Applications "$stage/Applications"
image="ui/iced/target/Weft_${version}_$(uname -m).dmg"
hdiutil create -volname Weft -srcfolder "$stage" -format UDZO -ov "$image"
hdiutil verify "$image"
if [[ ${1:-} == --sign ]]; then
    codesign --keychain "$keychain" --sign "$identity" --timestamp "$image"
    xcrun notarytool submit "$image" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
        --password "$APPLE_PASSWORD" --wait --timeout 25m
    xcrun stapler staple "$image"
    xcrun stapler validate "$image"
    codesign --verify --strict "$image"
    spctl --assess --type open --context context:primary-signature "$image"
fi
