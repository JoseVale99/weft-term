#!/usr/bin/env bash
# Package the same tested executable in all three Linux formats.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ui/iced/Cargo.toml | head -1)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $(uname -m) == x86_64 ]]
# Keep the published filename for old updaters, but make DNF recognize
# the rebuilt 1.0.1 RPM as newer than the original 1.0.1-1 package.
rpm_release=1
if [[ $version == 1.0.1 ]]; then
    rpm_release=2
fi
out=$PWD/ui/iced/target
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
root=$stage/root
install -Dm755 "$out/release/weft-iced" "$root/usr/bin/weft-iced"
install -Dm644 ui/iced/icons-app/128x128.png "$root/usr/share/icons/hicolor/128x128/apps/weft-iced.png"
mkdir -p "$root/usr/share/applications" "$root/usr/share/doc/weft-iced"
cat >"$root/usr/share/applications/weft-iced.desktop" <<'DESKTOP'
[Desktop Entry]
Name=Weft
Comment=Native terminal workspace
Exec=weft-iced
Icon=weft-iced
Type=Application
Terminal=false
Categories=System;TerminalEmulator;
DESKTOP
cp LICENSE README.md ui/iced/vendor/cosmic-text/LICENSE-* ui/iced/support/heritage-themes-license.txt "$root/usr/share/doc/weft-iced/"
cp ui/iced/icons/LICENSE "$root/usr/share/doc/weft-iced/lucide.txt"
mkdir "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<CONTROL
Package: weft-iced
Version: $version
Architecture: amd64
Maintainer: Weft contributors <weft@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6, libgcc-s1, libxkbcommon0, libfontconfig1, libvulkan1 | libgl1, curl
Recommends: pkexec | policykit-1
Description: Weft native terminal workspace
CONTROL
dpkg-deb --root-owner-group --build "$root" "$out/Weft_${version}_amd64.deb"
mv "$root/DEBIAN" "$stage/control"
cat >"$stage/weft.spec" <<SPEC
Name: weft-iced
Version: $version
Release: $rpm_release
Summary: Native terminal workspace
License: MIT
BuildArch: x86_64
Requires: libxkbcommon, fontconfig, /usr/bin/curl
Recommends: polkit
%description
Weft native terminal workspace
%install
mkdir -p %{buildroot}
cp -a "$root/usr" %{buildroot}/
%files
/usr/bin/weft-iced
/usr/share/applications/weft-iced.desktop
/usr/share/icons/hicolor/128x128/apps/weft-iced.png
/usr/share/doc/weft-iced
SPEC
rpmbuild --define "_tmppath $stage" --define "_topdir $stage/rpm" --define 'debug_package %{nil}' --define '__os_install_post %{nil}' -bb "$stage/weft.spec"
cp "$stage"/rpm/RPMS/x86_64/*.rpm "$out/Weft-$version-1.x86_64.rpm"
ln -s usr/bin/weft-iced "$root/AppRun"
ln -s usr/share/applications/weft-iced.desktop "$root/weft-iced.desktop"
ln -s usr/share/icons/hicolor/128x128/apps/weft-iced.png "$root/weft-iced.png"
runtime=${APPIMAGE_RUNTIME:-$stage/runtime}
if [[ ! -f $runtime ]]; then
    curl -fsSL --retry 3 https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 -o "$runtime"
fi
echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $runtime" | sha256sum -c -
image="$out/Weft_${version}_amd64.AppImage"
cp "$runtime" "$image"
mksquashfs "$root" "$stage/root.sfs" -all-root -noappend -comp zstd -no-progress
cat "$stage/root.sfs" >> "$image"
chmod 755 "$image"
