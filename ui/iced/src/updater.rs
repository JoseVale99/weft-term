use crate::{App, Message};
use iced::Task;
use ring::digest::{Context, SHA256};
use serde::Deserialize;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    process::Command,
    sync::Arc,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/JoseVale99/weft-term/releases/latest";
const DOWNLOAD: &str = "https://github.com/JoseVale99/weft-term/releases/download";
const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum State {
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading,
    Ready(Arc<Package>),
    Installing,
    Installed,
    Failed,
}

impl State {
    pub fn can_check(&self) -> bool {
        matches!(self, Self::Idle | Self::Current | Self::Failed)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Debug)]
pub struct Package {
    dir: tempfile::TempDir,
    asset: Asset,
    pub version: String,
}

fn version(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(numbers)
}

fn invalid() -> io::Error {
    io::Error::other("Invalid or unsupported Weft update")
}

fn command(program: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            std::path::PathBuf::from(
                std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
            )
            .join("System32")
            .join(program),
        );
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(not(windows))]
    {
        Command::new(format!("/usr/bin/{program}"))
    }
}

fn fetch(url: &str, dest: &Path, limit: u64, timeout: &str) -> io::Result<()> {
    let status = command(if cfg!(windows) { "curl.exe" } else { "curl" })
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
            timeout,
            "--user-agent",
            concat!("Weft/", env!("CARGO_PKG_VERSION")),
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .arg("--output")
        .arg(dest)
        .arg(url)
        .status()?;
    if !status.success() || fs::metadata(dest)?.len() > limit {
        return Err(invalid());
    }
    Ok(())
}

fn check() -> io::Result<State> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("release.json");
    fetch(API, &file, 1024 * 1024, "20")?;
    let release: Release = serde_json::from_slice(&fs::read(file)?)?;
    release.compare(VERSION)
}

impl Release {
    fn compare(self, installed: &str) -> io::Result<State> {
        let next = self
            .tag_name
            .strip_prefix('v')
            .and_then(version)
            .ok_or_else(invalid)?;
        if !self.draft && !self.prerelease && next > version(installed).ok_or_else(invalid)? {
            Ok(State::Available(self))
        } else {
            Ok(State::Current)
        }
    }

    fn download(self) -> io::Result<State> {
        let name = filename(&self.tag_name[1..])?;
        let asset = self
            .assets
            .into_iter()
            .find(|a| a.name == name)
            .ok_or_else(invalid)?;
        if asset.size == 0 || asset.size > LIMIT || asset.digest.is_none() {
            return Err(invalid());
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(&name);
        fetch(
            &format!("{DOWNLOAD}/{}/{name}", self.tag_name),
            &path,
            asset.size,
            "300",
        )?;
        verify(&path, &asset)?;
        Ok(State::Ready(Arc::new(Package {
            dir,
            asset,
            version: self.tag_name,
        })))
    }
}

fn verify(path: &Path, asset: &Asset) -> io::Result<()> {
    let mut file = fs::File::open(path)?;
    if file.metadata()?.len() != asset.size {
        return Err(invalid());
    }
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 32768];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    use std::fmt::Write;
    let mut digest = String::from("sha256:");
    for byte in hash.finish().as_ref() {
        write!(digest, "{byte:02x}").unwrap();
    }
    if asset.digest.as_ref() != Some(&digest) {
        return Err(invalid());
    }
    Ok(())
}

fn work(job: impl FnOnce() -> io::Result<State> + Send + 'static) -> Task<Message> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job().unwrap_or_else(|e| {
            eprintln!("Weft update: {e}");
            State::Failed
        }));
    });
    Task::perform(
        async move { rx.await.unwrap_or(State::Failed) },
        Message::UpdateResult,
    )
}

impl App {
    pub fn check_updates(&mut self) -> Task<Message> {
        self.updater = State::Checking;
        work(check)
    }
    pub fn download_update(&mut self) -> Task<Message> {
        let State::Available(release) = self.updater.clone() else {
            return Task::none();
        };
        self.updater = State::Downloading;
        work(move || release.download())
    }
    pub fn update_blocked(&self) -> bool {
        self.appearance_dirty()
            || self.document.as_ref().is_some_and(|doc| doc.dirty)
            || !self.drafts.is_empty()
            || self.transfer.is_some()
    }
    pub fn install_update(&mut self) -> Task<Message> {
        let State::Ready(package) = self.updater.clone() else {
            return Task::none();
        };
        if self.update_blocked() || self.panel != Some(crate::Panel::Settings) {
            return Task::none();
        }
        self.updater = State::Installing;
        #[cfg(windows)]
        {
            if install(&package).is_err() {
                self.updater = State::Failed;
                return Task::none();
            }
            self.updater = State::Installed;
            self.update(Message::Window(crate::Win::Exit))
        }
        #[cfg(not(windows))]
        work(move || {
            install(&package)?;
            Ok(State::Installed)
        })
    }
}

#[cfg(windows)]
fn filename(v: &str) -> io::Result<String> {
    Ok(format!("Weft_{v}_x64-setup.exe"))
}

#[cfg(windows)]
fn install(package: &Package) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe()?;
    let folder = exe.parent().ok_or_else(invalid)?;
    let path = package.dir.path().join(&package.asset.name);
    verify(&path, &package.asset)?;
    // NSIS requires /D as the final, unquoted argument, even for paths with spaces.
    let folder = folder
        .to_str()
        .ok_or_else(invalid)?
        .trim_start_matches(r"\\?\");
    // The UI exits immediately. Keep the installer available for NSIS
    // self-extraction, then remove the cached copy at the next launch.
    let cache = crate::workspace::profile().join("updates");
    fs::create_dir_all(&cache)?;
    let staged = tempfile::NamedTempFile::new_in(&cache)?;
    fs::copy(path, staged.path())?;
    verify(staged.path(), &package.asset)?;
    let setup = cache.join("Weft-setup.exe");
    drop(staged.persist(&setup)?);
    let mut child = Command::new(setup)
        .raw_arg(format!("/D={folder}"))
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(target_os = "linux")]
fn filename(v: &str) -> io::Result<String> {
    if std::env::var_os("APPIMAGE").is_some() {
        return Ok(format!("Weft_{v}_amd64.AppImage"));
    }
    if std::env::current_exe()? != Path::new("/usr/bin/weft-iced") {
        return Err(invalid());
    }
    if command("dpkg-query")
        .args(["-S", "/usr/bin/weft-iced"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"weft-iced:"))
    {
        return Ok(format!("Weft_{v}_amd64.deb"));
    }
    if command("rpm")
        .args(["-qf", "--qf", "%{NAME}", "/usr/bin/weft-iced"])
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout == b"weft-iced")
    {
        return Ok(format!("Weft-{v}-1.x86_64.rpm"));
    }
    Err(invalid())
}

#[cfg(target_os = "linux")]
fn install(package: &Package) -> io::Result<()> {
    let path = package.dir.path().join(&package.asset.name);
    verify(&path, &package.asset)?;
    if package.asset.name.ends_with(".AppImage") {
        let target = std::path::PathBuf::from(std::env::var_os("APPIMAGE").ok_or_else(invalid)?);
        if !target.is_absolute()
            || !target.is_file()
            || target.is_symlink()
            || target.extension().is_none_or(|e| e != "AppImage")
        {
            return Err(invalid());
        }
        return replace_image(&path, &target, &package.asset);
    }
    let args = if package.asset.name.ends_with(".deb") {
        ["/usr/bin/dpkg", "-i"]
    } else {
        ["/usr/bin/rpm", "-U"]
    };
    if !command("pkexec").args(args).arg(path).status()?.success() {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn replace_image(path: &Path, target: &Path, asset: &Asset) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let staged = tempfile::NamedTempFile::new_in(target.parent().ok_or_else(invalid)?)?;
    fs::copy(path, staged.path())?;
    verify(staged.path(), asset)?;
    fs::set_permissions(staged.path(), fs::Permissions::from_mode(0o755))?;
    staged.persist(target)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn filename(v: &str) -> io::Result<String> {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    Ok(format!("Weft_{v}_{arch}.dmg"))
}

#[cfg(target_os = "macos")]
fn install(package: &Package) -> io::Result<()> {
    let image = package.dir.path().join(&package.asset.name);
    verify(&image, &package.asset)?;
    let exe = std::env::current_exe()?;
    let app = exe.ancestors().nth(3).ok_or_else(invalid)?;
    if !app.ends_with("Weft.app") || !exe.ends_with("Contents/MacOS/weft-iced") {
        return Err(invalid());
    }
    let parent = app.parent().ok_or_else(invalid)?;
    let stage = tempfile::tempdir_in(parent)?;
    let mount = package.dir.path().join("volume");
    fs::create_dir(&mount)?;
    if !command("hdiutil")
        .args(["attach", "-readonly", "-nobrowse", "-mountpoint"])
        .arg(&mount)
        .arg(image)
        .status()?
        .success()
    {
        return Err(invalid());
    }
    let new = stage.path().join("Weft.app");
    let copied = command("ditto")
        .arg(mount.join("Weft.app"))
        .arg(&new)
        .status();
    let _ = command("hdiutil").arg("detach").arg(&mount).status();
    if !copied?.success()
        || !new.join("Contents/MacOS/weft-iced").is_file()
        || !command("codesign")
            .args(["--verify", "--strict"])
            .arg(&new)
            .status()?
            .success()
    {
        return Err(invalid());
    }
    replace_bundle(stage, app, &new)
}

#[cfg(target_os = "macos")]
fn replace_bundle(stage: tempfile::TempDir, app: &Path, new: &Path) -> io::Result<()> {
    let old = stage.path().join("previous.app");
    fs::rename(app, &old)?;
    if let Err(error) = fs::rename(new, app) {
        if fs::rename(&old, app).is_err() {
            eprintln!("Backup at {:?}", stage.keep());
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![],
        }
    }

    #[test]
    fn stable_updates_cross_minor_and_major_versions_without_intermediate_installs() {
        for (installed, latest) in [
            ("0.2.10", "v1.0.0"),
            ("1.0.0", "v1.0.1"),
            ("1.0.9", "v1.0.10"),
            ("1.0.0", "v1.1.0"),
            ("1.0.0", "v2.0.0"),
        ] {
            assert!(matches!(
                release(latest).compare(installed),
                Ok(State::Available(_))
            ));
        }
        assert!(matches!(
            release("v0.2.10").compare("1.0.0"),
            Ok(State::Current)
        ));
    }

    #[test]
    fn only_newer_stable_versions_offer_an_update() {
        assert!(matches!(
            release("v0.2.10").compare("0.2.9"),
            Ok(State::Available(_))
        ));
        for tag in ["v0.2.10", "v0.2.9"] {
            assert!(matches!(release(tag).compare("0.2.10"), Ok(State::Current)));
        }
        for tag in ["v0.2.11-beta", "v1", "v1.0.0/other", "v1.0.01"] {
            assert!(release(tag).compare("0.2.10").is_err());
        }
        let mut preview = release("v1.0.0");
        preview.prerelease = true;
        assert!(matches!(preview.compare("0.2.10"), Ok(State::Current)));
    }

    #[test]
    fn rejects_modified_or_truncated_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update");
        let asset = Asset {
            name: "update".into(),
            size: 3,
            digest: Some(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            ),
        };
        fs::write(&path, b"abc").unwrap();
        verify(&path, &asset).unwrap();
        #[cfg(target_os = "linux")]
        let installed = dir.path().join("Weft.AppImage");
        #[cfg(target_os = "linux")]
        {
            fs::write(&installed, b"old").unwrap();
            replace_image(&path, &installed, &asset).unwrap();
            assert_eq!(fs::read(&installed).unwrap(), b"abc");
        }
        for bad in [b"bad".as_slice(), b"ab"] {
            fs::write(&path, bad).unwrap();
            assert!(verify(&path, &asset).is_err());
            #[cfg(target_os = "linux")]
            {
                assert!(replace_image(&path, &installed, &asset).is_err());
                assert_eq!(fs::read(&installed).unwrap(), b"abc");
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn failed_bundle_replacement_restores_previous_app() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Weft.app");
        fs::create_dir(&app).unwrap();
        fs::write(app.join("version"), b"old").unwrap();
        let stage = tempfile::tempdir_in(dir.path()).unwrap();
        let missing = stage.path().join("Weft.app");
        assert!(replace_bundle(stage, &app, &missing).is_err());
        assert_eq!(fs::read(app.join("version")).unwrap(), b"old");
    }

    #[test]
    #[ignore = "downloads a real installer without executing it"]
    fn verify_published_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latest");
        fetch(API, &path, 1024 * 1024, "20").unwrap();
        let release: Release = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let latest = std::env::var("WEFT_TEST_LATEST").unwrap();
        assert_eq!(release.tag_name, latest);
        let state = release.clone().compare(VERSION).unwrap();
        if latest == format!("v{VERSION}") {
            assert!(matches!(state, State::Current));
        } else {
            assert!(matches!(state, State::Available(_)));
        }
        assert!(matches!(release.download().unwrap(), State::Ready(_)));
    }
}
