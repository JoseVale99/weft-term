//! Release artifacts: one portable archive plus the installer of this host.
//!
//! The same entry point (`cargo xtask package`) runs on every platform and
//! produces what the host can build with native tools: `dpkg-deb` and
//! `appimagetool` on Linux, `hdiutil` on macOS and WiX on Windows. A missing
//! tool is reported and skipped, so a developer without packaging tools still
//! gets the portable archive; `--strict` turns that into an error for CI.
//!
//! Every artifact gets a `sha256` entry in `SHA256SUMS` and, when `minisign`
//! is installed and `WEFT_SIGNING_KEY` points at a secret key, a signature.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Files copied into the archive, relative to the workspace root.
const DOCUMENTS: [(&str, &str); 2] = [
    // The user guide of this version travels with the binary it describes.
    ("docs/USER_GUIDE.md", "README.md"),
    ("LICENSE", "LICENSE"),
];

/// The bundle icons, drawn for Weft (not copied): the Tauri icon set is the
/// single source of truth for every platform.
const ICONS: &str = "ui/src-tauri/icons";

/// An icon in the freedesktop naming scheme, drawn for Weft (not copied).
const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
  <rect x="4" y="8" width="56" height="48" rx="8" fill="#101418"/>
  <path d="M16 22l8 6-8 6" fill="none" stroke="#7fd6a4" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M30 34h18" stroke="#7fd6a4" stroke-width="4" stroke-linecap="round"/>
</svg>
"##;

/// Desktop entry used by the `deb` and the AppImage.
const DESKTOP: &str = "[Desktop Entry]\nType=Application\nName=Weft\nComment=Terminal with blocks and agents\nExec=weft\nTerminal=false\nCategories=System;TerminalEmulator;\nIcon=weft\n";

/// Builds every artifact this host can produce into `out`.
pub(crate) fn build(out: &Path, strict: bool) -> io::Result<Vec<PathBuf>> {
    let root = workspace_root();
    let version = package_version(&root)?;
    let host = host();
    let name = format!("weft-{version}-{host}");
    let binary = root
        .join("target")
        .join("release")
        .join(format!("weft{}", std::env::consts::EXE_SUFFIX));
    if !binary.is_file() {
        return Err(io::Error::other(format!(
            "{} is missing; run the release build first",
            binary.display()
        )));
    }
    fs::create_dir_all(out)?;
    remove_stale(out);

    let staging = out.join(format!("{name}.tmp"));
    let _ = fs::remove_dir_all(&staging);
    let inside = staging.join(&name);
    fs::create_dir_all(&inside)?;
    let exe_name = format!("weft{}", std::env::consts::EXE_SUFFIX);
    fs::copy(&binary, inside.join(&exe_name))?;
    for (from, to) in DOCUMENTS {
        let source = root.join(from);
        if source.is_file() {
            fs::copy(&source, inside.join(to))?;
        }
    }
    let integration = inside.join("weft-integration.sh");
    let script = Command::new(&binary)
        .arg("integration")
        .arg("bash")
        .output()?
        .stdout;
    fs::write(&integration, script)?;

    let tarball = out.join(format!("{name}.tar.gz"));
    tar_tree(&staging, &tarball, &name)?;
    let mut artifacts = vec![tarball];

    // The platform installers reuse the unpacked tree, which is why it is
    // still around here: one binary, three wrappers.
    let extras = match std::env::consts::OS {
        "linux" => linux_installers(out, &staging, &name, &version, strict)?,
        "macos" => macos_installer(out, &staging, &name, &version, strict)?,
        "windows" => windows_installer(out, &staging, &name, &version, strict)?,
        _ => Vec::new(),
    };
    artifacts.extend(extras);
    fs::remove_dir_all(&staging)?;

    write_checksums(out, &artifacts)?;
    sign(out, &artifacts)?;
    Ok(artifacts)
}

/// Packs the staging tree into the tarball.
///
/// `tar` runs with `current_dir` on the staging tree, so a relative
/// archive path (`dist/...`) would resolve inside the staging directory
/// and fail. The CI passes `--out dist`, which is relative: the archive
/// is always handed over as an absolute path.
fn tar_tree(staging: &Path, tarball: &Path, name: &str) -> io::Result<()> {
    let parent = tarball
        .parent()
        .ok_or_else(|| io::Error::other("tarball without a parent directory"))?;
    let file_name = tarball
        .file_name()
        .ok_or_else(|| io::Error::other("tarball without a file name"))?;
    let absolute = parent.canonicalize()?.join(file_name);
    let status = Command::new("tar")
        .current_dir(staging)
        .arg("-czf")
        .arg(&absolute)
        .arg(name)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("tar failed"))
    }
}

/// Drops the artifacts of a previous run so a release directory never mixes
/// two versions.
fn remove_stale(out: &Path) {
    let Ok(entries) = fs::read_dir(out) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Every artifact starts with `weft-` or `weft_`; anything else in the
        // directory belongs to the user and is left alone.
        let stale = name.starts_with("weft-")
            || name.starts_with("weft_")
            || name == "SHA256SUMS"
            || name == "SHA256SUMS.minisig"
            || name == "Weft.AppDir";
        if stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// `deb` and AppImage, built from the unpacked archive.
fn linux_installers(
    out: &Path,
    staging: &Path,
    name: &str,
    version: &str,
    strict: bool,
) -> io::Result<Vec<PathBuf>> {
    let tree = staging.join(name);
    let mut artifacts = Vec::new();
    let tarball = out.join(format!("{name}.tar.gz"));
    let deb = deb(out, &tree, version, strict)?;
    artifacts.extend(deb);
    let rpm = rpm(out, &tarball, name, version, strict)?;
    artifacts.extend(rpm);
    // The AppImage is an extra: a host without `appimagetool` still ships the
    // tarball, the deb and the rpm, which is what the release job requires.
    let image = appimage(out, &tree, version, false)?;
    artifacts.extend(image);
    Ok(artifacts)
}

/// RPM built from the already-packed tarball: the sources are identical to
/// what the portable archive ships, so the spec needs no build step.
fn rpm(
    out: &Path,
    tarball: &Path,
    name: &str,
    version: &str,
    strict: bool,
) -> io::Result<Vec<PathBuf>> {
    // RPM names the architecture exactly like Rust does.
    let architecture = std::env::consts::ARCH;
    let top = out.join("rpmbuild");
    let _ = fs::remove_dir_all(&top);
    let sources = top.join("SOURCES");
    let specs = top.join("SPECS");
    fs::create_dir_all(&sources)?;
    fs::create_dir_all(&specs)?;
    // rpm bakes _topdir into the generated %prep scripts, so a relative
    // path (the CI's --out dist) breaks their cd commands.
    let top = absolute_path(&top)?;
    fs::copy(tarball, sources.join(format!("weft-{version}.tar.gz")))?;
    let spec = specs.join("weft.spec");
    fs::write(&spec, rpm_spec(name, version, architecture))?;

    let status = Command::new("rpmbuild")
        .arg("-bb")
        .args(["--define", &format!("_topdir {}", top.display())])
        .args(["--target", architecture])
        .arg(&spec)
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => {
            let _ = fs::remove_dir_all(&top);
            return Err(io::Error::other(format!("rpmbuild failed with {status}")));
        }
        Err(error) if strict => {
            let _ = fs::remove_dir_all(&top);
            return Err(io::Error::other(format!("no rpmbuild: {error}")));
        }
        Err(error) => {
            println!("package: no rpm, rpmbuild is not available ({error})");
            let _ = fs::remove_dir_all(&top);
            return Ok(Vec::new());
        }
    }
    // The release tag gains a dist suffix on RPM-based hosts, so the file
    // is located instead of guessed.
    let built = top.join("RPMS").join(architecture);
    let mut found = Vec::new();
    for entry in fs::read_dir(&built)? {
        let entry = entry?;
        let file = entry.file_name();
        if file.to_string_lossy().starts_with("weft-") {
            found.push(entry.path());
        }
    }
    if found.len() != 1 {
        return Err(io::Error::other(format!(
            "expected one rpm, found {} under {}",
            found.len(),
            built.display()
        )));
    }
    let target = out.join(format!("weft_{version}_{architecture}.rpm"));
    let _ = fs::remove_file(&target);
    // The staging area must be outside the build tree: the tree is
    // removed before the artifact reaches its final name.
    let moved = out.join(format!(".{architecture}.rpm.moving"));
    fs::rename(&found[0], &moved)?;
    fs::remove_dir_all(&top)?;
    fs::rename(&moved, &target)?;
    Ok(vec![target])
}

/// The spec is generated so the version has one source of truth.
fn rpm_spec(name: &str, version: &str, architecture: &str) -> String {
    format!(
        r#"Name:           weft
Version:        {version}
Release:        1%{{?dist}}
Summary:        Terminal with blocks and agents
License:        MIT
URL:            https://github.com/JoseVale99/weft-term
Source0:        weft-{version}.tar.gz
BuildArch:      {architecture}

%define debug_package %{{nil}}

%description
A native terminal written in Rust: commands become blocks with an exit
code, a directory and a duration, and an assistant can propose the next
one.

%prep
%setup -q -n {name}

%install
install -Dm755 weft %{{buildroot}}/usr/bin/weft

%files
/usr/bin/weft
%doc README.md LICENSE
"#,
        name = name,
        version = version,
        architecture = architecture,
    )
}

fn deb(out: &Path, tree: &Path, version: &str, strict: bool) -> io::Result<Vec<PathBuf>> {
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    let package = out.join(format!("weft_{version}_{architecture}"));
    let _ = fs::remove_dir_all(&package);
    let payload = package.join("usr").join("bin");
    fs::create_dir_all(&payload)?;
    fs::copy(tree.join("weft"), payload.join("weft"))?;
    let docs = package.join("usr").join("share").join("doc").join("weft");
    fs::create_dir_all(&docs)?;
    for file in ["README.md", "LICENSE"] {
        if tree.join(file).is_file() {
            fs::copy(tree.join(file), docs.join(file))?;
        }
    }
    let applications = package.join("usr").join("share").join("applications");
    fs::create_dir_all(&applications)?;
    fs::write(applications.join("weft.desktop"), DESKTOP)?;
    let icons = package
        .join("usr")
        .join("share")
        .join("icons")
        .join("hicolor")
        .join("scalable")
        .join("apps");
    fs::create_dir_all(&icons)?;
    fs::write(icons.join("weft.svg"), ICON)?;
    let size = directory_size(&package)? / 1024;
    let control = package.join("DEBIAN");
    fs::create_dir_all(&control)?;
    fs::write(
        control.join("control"),
        format!(
            "Package: weft\nVersion: {version}\nSection: utils\nPriority: optional\nArchitecture: {architecture}\nInstalled-Size: {size}\nMaintainer: Weft contributors <weft@example.invalid>\nHomepage: https://github.com/JoseVale99/weft-term\nDescription: terminal with blocks and agents\n A native terminal written in Rust: commands become blocks with an exit\n code, a directory and a duration, and an assistant can propose the next\n one.\n",
        ),
    )?;
    let target = out.join(format!("weft_{version}_{architecture}.deb"));
    let _ = fs::remove_file(&target);
    match Command::new("dpkg-deb")
        .args(["--root-owner-group", "-Zxz", "--build"])
        .arg(&package)
        .arg(&target)
        .status()
    {
        Ok(status) if status.success() => {
            fs::remove_dir_all(&package)?;
            Ok(vec![target])
        }
        Ok(status) => {
            let _ = fs::remove_dir_all(&package);
            Err(io::Error::other(format!("dpkg-deb failed with {status}")))
        }
        Err(error) if strict => Err(io::Error::other(format!("no dpkg-deb: {error}"))),
        Err(error) => {
            println!("package: no deb, dpkg-deb is not available ({error})");
            let _ = fs::remove_dir_all(&package);
            Ok(Vec::new())
        }
    }
}

fn appimage(out: &Path, tree: &Path, version: &str, strict: bool) -> io::Result<Vec<PathBuf>> {
    let appdir = out.join("Weft.AppDir");
    let _ = fs::remove_dir_all(&appdir);
    let binaries = appdir.join("usr").join("bin");
    fs::create_dir_all(&binaries)?;
    fs::copy(tree.join("weft"), binaries.join("weft"))?;
    for file in ["README.md", "LICENSE"] {
        if tree.join(file).is_file() {
            fs::copy(tree.join(file), appdir.join(file))?;
        }
    }
    fs::write(appdir.join("weft.svg"), ICON)?;
    fs::write(appdir.join("weft.desktop"), DESKTOP)?;
    // AppRun is what the AppImage runs; it must find the payload.
    let run = appdir.join("AppRun");
    fs::write(
        &run,
        "#!/bin/sh\nHERE=$(dirname \"$(readlink -f \"$0\")\")\nexec \"$HERE/usr/bin/weft\" \"$@\"\n",
    )?;
    // `chmod` rather than `PermissionsExt`, which only exists on Unix and
    // would fail to compile on the Windows host.
    let status = Command::new("chmod").arg("+x").arg(&run).status()?;
    if !status.success() {
        return Err(io::Error::other("chmod failed"));
    }

    let target = out.join(format!("weft-{version}-{}.AppImage", host()));
    match Command::new("appimagetool")
        .arg(&appdir)
        .arg(&target)
        .env("ARCH", std::env::consts::ARCH)
        .status()
    {
        Ok(status) if status.success() => {
            fs::remove_dir_all(&appdir)?;
            Ok(vec![target])
        }
        Ok(status) => {
            let _ = fs::remove_dir_all(&appdir);
            Err(io::Error::other(format!(
                "appimagetool failed with {status}"
            )))
        }
        Err(error) if strict => Err(io::Error::other(format!("no appimagetool: {error}"))),
        Err(error) => {
            println!("package: no AppImage, appimagetool is not available ({error})");
            let _ = fs::remove_dir_all(&appdir);
            Ok(Vec::new())
        }
    }
}

fn macos_installer(
    out: &Path,
    staging: &Path,
    name: &str,
    version: &str,
    strict: bool,
) -> io::Result<Vec<PathBuf>> {
    let tree = staging.join(name);
    let bundle = staging.join("Weft.app");
    let macos = bundle.join("Contents").join("MacOS");
    fs::create_dir_all(&macos)?;
    fs::copy(tree.join("weft"), macos.join("weft"))?;
    let resources = bundle.join("Contents").join("Resources");
    fs::create_dir_all(&resources)?;
    fs::write(resources.join("weft.svg"), ICON)?;
    // macOS bundles need a real .icns; the SVG alone never reaches the Dock.
    fs::copy(
        workspace_root().join(ICONS).join("icon.icns"),
        resources.join("weft.icns"),
    )?;
    fs::write(
        bundle.join("Contents").join("Info.plist"),
        info_plist(version),
    )?;
    let target = out.join(format!("weft-{version}-{}.dmg", host()));
    let status = Command::new("hdiutil")
        .args(["create", "-volname", "Weft", "-srcfolder"])
        .arg(&bundle)
        .args(["-ov", "-format", "UDZO"])
        .arg(&target)
        .status();
    let _ = fs::remove_dir_all(&bundle);
    match status {
        Ok(status) if status.success() => Ok(vec![target]),
        Ok(status) => Err(io::Error::other(format!("hdiutil failed with {status}"))),
        Err(error) if strict => Err(io::Error::other(format!("no hdiutil: {error}"))),
        Err(error) => {
            println!("package: no dmg, hdiutil is not available ({error})");
            Ok(Vec::new())
        }
    }
}

/// `Info.plist` of the macOS bundle; the icon comes from Resources/weft.icns.
fn info_plist(version: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n  <key>CFBundleName</key><string>Weft</string>\n  <key>CFBundleIdentifier</key><string>dev.weft.terminal</string>\n  <key>CFBundleExecutable</key><string>weft</string>\n  <key>CFBundlePackageType</key><string>APPL</string>\n  <key>CFBundleIconFile</key><string>weft</string>\n  <key>CFBundleShortVersionString</key><string>{version}</string>\n  <key>LSMinimumSystemVersion</key><string>11.0</string>\n</dict></plist>\n",
        version = version,
    )
}

/// `Path::canonicalize` on Windows returns verbatim `\\?\` paths, which
/// light.exe cannot open (LGHT0103). Strips the prefix when present.
fn readable_path(path: PathBuf) -> PathBuf {
    let text = match path.into_os_string().into_string() {
        Ok(text) => text,
        Err(raw) => return PathBuf::from(raw),
    };
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => PathBuf::from(text),
    }
}

/// Canonicalizes the directory and re-joins the file name: the referenced
/// file may not exist yet, and `light.exe` must receive absolute paths.
fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("path without a parent directory"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("path without a file name"))?;
    Ok(readable_path(parent.canonicalize()?.join(name)))
}

/// WiX source for the MSI; generated so the version has one source of truth.
fn wix_source(version: &str, binary: &Path, licence: &Path, icon: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
  <Product Id="9f2b6f0d-6d1c-4f5e-9d8a-1c2b3a4d5e6f" Name="Weft" Language="1033" Version="{version}" Manufacturer="Weft contributors" UpgradeCode="7b6f0e4a-2d1c-4a3b-8f9e-0d1c2b3a4d5e">
    <Package InstallerVersion="500" Compressed="yes" InstallScope="perMachine" />
    <Property Id="ARPPRODUCTICON">WeftIcon.ico</Property>
    <Icon Id="WeftIcon.ico" SourceFile="{icon}" />
    <MajorUpgrade DowngradeErrorMessage="A newer Weft is already installed." />
    <Media Id="1" Cabinet="weft.cab" EmbedCab="yes" />
    <Directory Id="TARGETDIR" Name="SourceDir">
      <Directory Id="ProgramFiles64Folder" Name="PFiles">
        <Directory Id="INSTALLDIR" Name="Weft">
          <Component Id="Binary" Guid="2a3b4c5d-6e7f-4a8b-9c0d-1e2f3a4b5c6d">
            <File Id="WeftExe" Source="{binary}" KeyPath="yes" />
          </Component>
          <Component Id="Licence" Guid="3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f">
            <File Id="LicenceFile" Source="{licence}" />
          </Component>
        </Directory>
      </Directory>
    </Directory>
    <Feature Id="Main" Title="Weft" Level="1">
      <ComponentRef Id="Binary" />
      <ComponentRef Id="Licence" />
    </Feature>
  </Product>
</Wix>
"#,
        version = version,
        icon = icon.display(),
        binary = binary.display(),
        licence = licence.display(),
    )
}

fn windows_installer(
    out: &Path,
    staging: &Path,
    name: &str,
    version: &str,
    strict: bool,
) -> io::Result<Vec<PathBuf>> {
    let tree = staging.join(name);
    let source = staging.join("weft.wxs");
    // The MSI needs the icon file next to its sources for ARPPRODUCTICON.
    let icon = staging.join("weft.ico");
    fs::copy(workspace_root().join(ICONS).join("icon.ico"), &icon)?;
    // WiX resolves relative SourceFile values against the .wxs location,
    // not the caller's working directory, so with the CI's relative
    // `--out dist` light.exe could not find the payload. Every path
    // embedded in the .wxs is absolute.
    let payload: io::Result<Vec<PathBuf>> = [tree.join("weft.exe"), tree.join("LICENSE"), icon]
        .iter()
        .map(|p| absolute_path(p))
        .collect();
    let payload = payload?;
    // Without a 64-bit package, WiX flags the components as 32-bit in a
    // 64-bit directory (ICE80). WiX v3 takes the architecture as a
    // candle flag; the Package element has no Platform attribute there.
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    fs::write(
        &source,
        wix_source(version, &payload[0], &payload[1], &payload[2]),
    )?;
    let wixobj = staging.join("weft.wixobj");
    let compiled = Command::new("candle.exe")
        .arg("-nologo")
        .arg("-arch")
        .arg(arch)
        .arg("-out")
        .arg(&wixobj)
        .arg(&source)
        .status();
    match compiled {
        Ok(status) if status.success() => {}
        Ok(status) => return Err(io::Error::other(format!("candle.exe failed with {status}"))),
        Err(error) if strict => return Err(io::Error::other(format!("no WiX: {error}"))),
        Err(error) => {
            println!("package: no msi, WiX is not available ({error})");
            return Ok(Vec::new());
        }
    }
    let target = out.join(format!("weft-{version}-{}.msi", host()));
    let status = Command::new("light.exe")
        .arg("-nologo")
        .args(["-ext", "WixUIExtension"])
        .arg("-out")
        .arg(&target)
        .arg(&wixobj)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("light.exe failed with {status}")));
    }
    // WiX debug data is build-time noise; the release only ships the msi.
    let _ = fs::remove_file(target.with_extension("wixpdb"));
    Ok(vec![target])
}

/// `SHA256SUMS`, relative names so the file travels with the artifacts.
fn write_checksums(out: &Path, artifacts: &[PathBuf]) -> io::Result<()> {
    let mut body = String::new();
    for artifact in artifacts {
        let digest = sha256(artifact)?;
        let name = artifact.file_name().unwrap_or_default().to_string_lossy();
        body.push_str(&format!("{digest}  {name}\n"));
    }
    fs::write(out.join("SHA256SUMS"), body)
}

/// Signs every artifact with `minisign` when a key is configured.
///
/// The key is a path in `WEFT_SIGNING_KEY`, never a secret in the repository;
/// without it the release ships checksums only and says so.
fn sign(out: &Path, artifacts: &[PathBuf]) -> io::Result<()> {
    let Ok(key) = std::env::var("WEFT_SIGNING_KEY") else {
        return Ok(());
    };
    for artifact in artifacts {
        let status = Command::new("minisign")
            .args(["-S", "-s", &key, "-m"])
            .arg(artifact)
            .status();
        match status {
            Ok(status) if status.success() => {}
            Ok(status) => return Err(io::Error::other(format!("minisign failed with {status}"))),
            Err(error) => {
                println!("package: unsigned, minisign is not available ({error})");
                let _ = out;
                return Ok(());
            }
        }
    }
    Ok(())
}

/// `sha256sum`-compatible digest of one file.
fn sha256(path: &Path) -> io::Result<String> {
    #[cfg(windows)]
    let output = Command::new("certutil.exe")
        .arg("-hashfile")
        .arg(path)
        .arg("SHA256")
        .output()?;
    #[cfg(not(windows))]
    let output = Command::new("sha256sum").arg(path).output().or_else(|_| {
        Command::new("shasum")
            .args(["-a", "256"])
            .arg(path)
            .output()
    })?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "SHA256 failed for {}: {}",
            path.display(),
            output.status
        )));
    }
    // CertUtil surrounds the digest with localized messages. GNU sha256sum
    // prefixes a backslash when escaping the filename.
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(|word| word.strip_prefix('\\').unwrap_or(word))
        .find(|word| word.len() == 64 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| io::Error::other(format!("missing SHA256 for {}", path.display())))
}

fn directory_size(path: &Path) -> io::Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        total += if metadata.is_dir() {
            directory_size(&entry.path())?
        } else {
            metadata.len()
        };
    }
    Ok(total)
}

/// Version in the `weft` manifest, read without a TOML dependency.
fn package_version(root: &Path) -> io::Result<String> {
    let manifest = root.join("crates").join("weft").join("Cargo.toml");
    let text = fs::read_to_string(&manifest)?;
    let mut table = "";
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            table = line;
            continue;
        }
        if line.starts_with("version") && table == "[package]" {
            let (_, value) = line.split_once('=').unwrap_or(("", ""));
            let value = value.trim().trim_matches('"');
            if value.starts_with('{') {
                // `version.workspace = true` inherits the workspace version.
                return workspace_version(root);
            }
            return Ok(value.to_owned());
        }
    }
    workspace_version(root)
}

fn workspace_version(root: &Path) -> io::Result<String> {
    let text = fs::read_to_string(root.join("Cargo.toml"))?;
    let mut table = "";
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            table = line;
            continue;
        }
        if table == "[workspace.package]" && line.starts_with("version") {
            let (_, value) = line.split_once('=').unwrap_or(("", ""));
            return Ok(value.trim().trim_matches('"').to_owned());
        }
    }
    Err(io::Error::other("no version in the manifests"))
}

fn host() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Workspace root: the first ancestor whose manifest declares `[workspace]`.
///
/// A crate manifest is closer than the workspace one, so the search cannot stop
/// at the first `Cargo.toml`; tests run with the crate as the working directory.
fn workspace_root() -> PathBuf {
    let start = std::env::var("CARGO_MANIFEST_DIR").map_or_else(
        |_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        PathBuf::from,
    );
    let mut directory = start;
    loop {
        if std::fs::read_to_string(directory.join("Cargo.toml"))
            .is_ok_and(|text| text.lines().any(|line| line.trim() == "[workspace]"))
        {
            return directory;
        }
        if !directory.pop() {
            return PathBuf::from(".");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tarball_lands_in_the_output_even_when_tar_runs_inside_the_staging_tree() {
        // Regression for the first release run: `tar` runs with its working
        // directory on the staging tree, so the CI's relative `--out dist`
        // resolved to a directory that did not exist and the packaging died
        // on all three platforms.
        let base = std::env::temp_dir().join(format!("weft-tar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let staging = base.join("staging/weft-0.0.0");
        fs::create_dir_all(&staging).expect("staging");
        fs::write(staging.join("weft"), b"binary").expect("binary");
        // Relative on purpose: this is what the CI passes.
        let out = "dist-from-test";
        fs::create_dir_all(out).expect("out");
        let tarball = Path::new(out).join("weft-0.0.0-x.tar.gz");

        tar_tree(&base.join("staging"), &tarball, "weft-0.0.0").expect("tar");

        assert!(
            !fs::read(&tarball).expect("tarball").is_empty(),
            "a non-empty tarball must exist at the relative output path"
        );
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(out);
    }

    #[test]
    fn verbatim_windows_paths_become_readable_without_the_prefix() {
        // Regression for the first release run: light.exe answers LGHT0103
        // when a SourceFile carries the verbatim \\?\ prefix that
        // canonicalize produces on Windows.
        assert_eq!(
            readable_path(PathBuf::from(r"\\?\C:\dist\weft.exe")),
            PathBuf::from(r"C:\dist\weft.exe")
        );
        assert_eq!(
            readable_path(PathBuf::from(r"\\?\UNC\server\share\weft.exe")),
            PathBuf::from(r"\\server\share\weft.exe")
        );
        assert_eq!(
            readable_path(PathBuf::from("/tmp/weft.exe")),
            PathBuf::from("/tmp/weft.exe")
        );
    }

    #[test]
    fn the_msi_payload_is_embedded_with_absolute_paths() {
        // Regression for the first release run: WiX resolves relative
        // SourceFile values against the .wxs location, so with the CI's
        // relative --out dist light.exe could not find weft.exe.
        let base = std::env::temp_dir().join(format!("weft-wix-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let staging = base.join("dist/staging");
        fs::create_dir_all(staging.join("tree")).expect("staging");
        fs::write(staging.join("tree/weft.exe"), b"exe").expect("exe");
        fs::write(staging.join("LICENSE"), b"license").expect("license");
        fs::write(staging.join("weft.ico"), b"ico").expect("icon");
        let paths: io::Result<Vec<PathBuf>> = [
            staging.join("tree/weft.exe"),
            staging.join("LICENSE"),
            staging.join("weft.ico"),
        ]
        .iter()
        .map(|p| absolute_path(p))
        .collect();
        let paths = paths.expect("absolute paths");
        let source = wix_source("1.2.3", &paths[0], &paths[1], &paths[2]);

        assert!(
            !source.contains("SourceFile=\"dist"),
            "no SourceFile may stay relative: {source}"
        );
        assert!(source.contains("weft.exe"), "the exe is embedded: {source}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_rpm_spec_unpacks_the_same_tarball_the_release_ships() {
        let spec = rpm_spec("weft-0.1.0-linux-x86_64", "0.1.0", "x86_64");
        assert!(spec.contains("Version:        0.1.0"));
        assert!(spec.contains("Source0:        weft-0.1.0.tar.gz"));
        assert!(spec.contains("%setup -q -n weft-0.1.0-linux-x86_64"));
        assert!(spec.contains("BuildArch:      x86_64"));
        assert!(spec.contains("/usr/bin/weft"));
    }

    #[test]
    fn rpm_packages_the_same_tarball_the_release_ships() {
        // Needs a host rpmbuild; the ubuntu CI job installs one.
        if Command::new("rpmbuild").arg("--version").output().is_err() {
            return;
        }
        let base = std::env::temp_dir().join(format!("weft-rpm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let name = format!("weft-0.1.0-{}", host());
        let tree = base.join("pkg").join(&name);
        fs::create_dir_all(&tree).expect("tree");
        fs::write(tree.join("weft"), b"binary").expect("binary");
        fs::write(tree.join("README.md"), b"guide").expect("guide");
        fs::write(tree.join("LICENSE"), b"MIT").expect("license");
        let out = base.join("dist");
        fs::create_dir_all(&out).expect("out");
        let tarball = out.join(format!("{name}.tar.gz"));
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&tarball)
            .arg("-C")
            .arg(base.join("pkg"))
            .arg(&name)
            .status()
            .expect("tar");
        assert!(status.success());

        let artifacts = rpm(&out, &tarball, &name, "0.1.0", false).expect("rpm");

        assert_eq!(artifacts.len(), 1);
        let target = out.join(format!("weft_0.1.0_{}.rpm", std::env::consts::ARCH));
        assert!(target.is_file(), "the rpm must survive the tree cleanup");
        assert!(
            !out.join("rpmbuild").exists(),
            "the build tree must go away"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn every_platform_installer_has_its_icon_source() {
        let root = workspace_root().join(ICONS);
        // macOS needs a real .icns and Windows an .ico: both are generated
        // once from the drawn PNG and must never go missing.
        assert!(root.join("icon.icns").is_file(), "missing icon.icns");
        assert!(root.join("icon.ico").is_file(), "missing icon.ico");
        assert!(
            root.join("128x128.png").is_file(),
            "missing icon.png source"
        );
    }

    #[test]
    fn the_macos_bundle_declares_its_icon_and_the_msi_its_installer_icon() {
        assert!(info_plist("1.2.3").contains("<key>CFBundleIconFile</key><string>weft</string>"));
        let source = wix_source(
            "1.2.3",
            Path::new("weft.exe"),
            Path::new("LICENSE"),
            Path::new("staging/weft.ico"),
        );
        assert!(source.contains("<Property Id=\"ARPPRODUCTICON\">WeftIcon.ico</Property>"));
        assert!(source.contains("SourceFile=\"staging/weft.ico\""));
    }

    #[test]
    fn the_version_comes_from_the_workspace() {
        let root = workspace_root();
        let version = package_version(&root).expect("version");
        assert!(!version.is_empty());
        assert!(
            version
                .chars()
                .next()
                .is_some_and(|first| first.is_ascii_digit())
        );
    }

    #[test]
    fn a_digest_matches_even_when_the_path_contains_backslashes() {
        let path = std::env::temp_dir().join(format!("weft-sha-{}", std::process::id()));
        // On Unix, put a backslash in the filename to exercise GNU escaping too.
        #[cfg(unix)]
        let path = path.with_extension("back\\slash");
        fs::write(&path, b"weft").expect("write");
        let digest = sha256(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(
            digest.expect("digest"),
            "e627e2237f44543d8b79e2772a7cc79f6c8d0ea2854eef84f69fbef586339c91"
        );
    }

    #[test]
    fn the_desktop_entry_points_at_the_binary() {
        assert!(DESKTOP.contains("Exec=weft"));
        assert!(DESKTOP.contains("Icon=weft"));
    }
}
