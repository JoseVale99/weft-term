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
    #[cfg(target_os = "linux")]
    RpmFallback(url::Url, RpmFailure),
    Failed,
}

impl State {
    pub fn can_check(&self) -> bool {
        #[cfg(target_os = "linux")]
        if matches!(self, Self::RpmFallback(..)) {
            return true;
        }
        matches!(self, Self::Idle | Self::Current | Self::Failed)
    }
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpmFailure {
    Download,
    Verification,
    Cancelled,
    Authorization,
    Installation,
}

#[cfg(target_os = "linux")]
impl RpmFailure {
    fn authorization_status(code: Option<i32>) -> Self {
        match code {
            Some(126) => Self::Cancelled,
            Some(127) => Self::Authorization,
            _ => Self::Installation,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    pub rpm_url: Option<url::Url>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    size: Option<u64>,
    digest: Option<String>,
}

#[derive(Debug)]
pub struct Package {
    dir: tempfile::TempDir,
    asset: Asset,
    pub version: String,
}

#[cfg(target_os = "linux")]
impl Package {
    pub fn rpm_url(&self) -> Option<url::Url> {
        let v = self.version.strip_prefix('v')?;
        version(v)?;
        if self.asset.name != format!("Weft-{v}-1.x86_64.rpm") {
            return None;
        }
        url::Url::parse(&format!("{DOWNLOAD}/{}/{}", self.version, self.asset.name)).ok()
    }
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
    latest_release()?.compare(VERSION)
}

fn latest_release() -> io::Result<Release> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("release.json");
    if fetch(API, &file, 1024 * 1024, "20").is_ok() {
        return Ok(serde_json::from_slice(&fs::read(file)?)?);
    }
    // The public API may be rate-limited on shared networks. The release's
    // own manifest is independent of the API and still pins each digest.
    let sums = dir.path().join("SHA256SUMS");
    fetch(
        "https://github.com/JoseVale99/weft-term/releases/latest/download/SHA256SUMS",
        &sums,
        16384,
        "20",
    )?;
    from_checksums(&fs::read_to_string(sums)?)
}

fn from_checksums(text: &str) -> io::Result<Release> {
    let mut assets = Vec::new();
    let mut release = None;
    for line in text.lines() {
        let (hash, name) = line.split_once("  ").ok_or_else(invalid)?;
        if hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || assets.iter().any(|a: &Asset| a.name == name)
        {
            return Err(invalid());
        }
        let v = name
            .strip_prefix("Weft_")
            .and_then(|s| s.split_once('_'))
            .or_else(|| name.strip_prefix("Weft-").and_then(|s| s.split_once('-')))
            .map(|(v, _)| v)
            .ok_or_else(invalid)?;
        if version(v).is_none() || release.replace(v).is_some_and(|prev| prev != v) {
            return Err(invalid());
        }
        assets.push(Asset {
            name: name.to_owned(),
            size: None,
            digest: Some(format!("sha256:{hash}")),
        });
    }
    Ok(Release {
        tag_name: format!("v{}", release.ok_or_else(invalid)?),
        draft: false,
        prerelease: false,
        assets,
        #[cfg(target_os = "linux")]
        rpm_url: None,
    })
}

impl Release {
    fn compare(self, installed: &str) -> io::Result<State> {
        let next = self
            .tag_name
            .strip_prefix('v')
            .and_then(version)
            .ok_or_else(invalid)?;
        if !self.draft && !self.prerelease && next > version(installed).ok_or_else(invalid)? {
            #[cfg(target_os = "linux")]
            let release = {
                let mut release = self;
                if let Ok(name) = filename(&release.tag_name[1..]) {
                    release.rpm_url = release.rpm_url_for(&name);
                }
                release
            };
            #[cfg(not(target_os = "linux"))]
            let release = self;
            Ok(State::Available(release))
        } else {
            Ok(State::Current)
        }
    }

    #[cfg(target_os = "linux")]
    fn rpm_url_for(&self, name: &str) -> Option<url::Url> {
        let v = self.tag_name.strip_prefix('v')?;
        version(v)?;
        if self.draft
            || self.prerelease
            || name != format!("Weft-{v}-1.x86_64.rpm")
            || !self.assets.iter().any(|asset| asset.name == name)
        {
            return None;
        }
        url::Url::parse(&format!("{DOWNLOAD}/{}/{name}", self.tag_name)).ok()
    }

    fn download(self) -> io::Result<State> {
        let name = filename(&self.tag_name[1..])?;
        let asset = self
            .assets
            .into_iter()
            .find(|a| a.name == name)
            .ok_or_else(invalid)?;
        if asset.size.is_some_and(|size| size == 0 || size > LIMIT) || asset.digest.is_none() {
            return Err(invalid());
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(&name);
        fetch(
            &format!("{DOWNLOAD}/{}/{name}", self.tag_name),
            &path,
            asset.size.unwrap_or(LIMIT),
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
    let size = file.metadata()?.len();
    if size == 0 || size > LIMIT || asset.size.is_some_and(|expected| expected != size) {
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
        work(move || {
            #[cfg(target_os = "linux")]
            let rpm_url = release.rpm_url.clone();
            let result = release.download();
            #[cfg(target_os = "linux")]
            if let (Err(e), Some(url)) = (&result, rpm_url) {
                eprintln!("Weft RPM download: {e}");
                return Ok(State::RpmFallback(url, RpmFailure::Download));
            }
            result
        })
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
            #[cfg(target_os = "linux")]
            if let Some(url) = package.rpm_url() {
                return Ok(rpm_install_result(url, install_rpm(&package)));
            }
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
fn rpm_install_result(url: url::Url, result: Result<(), RpmFailure>) -> State {
    match result {
        Ok(()) => State::Installed,
        Err(reason) => State::RpmFallback(url, reason),
    }
}

#[cfg(target_os = "linux")]
fn install_rpm(package: &Package) -> Result<(), RpmFailure> {
    let path = package.dir.path().join(&package.asset.name);
    verify(&path, &package.asset).map_err(|e| {
        eprintln!("Weft RPM verification: {e}");
        RpmFailure::Verification
    })?;
    let status = command("pkexec")
        .args(["--disable-internal-agent", "/usr/bin/rpm", "-U"])
        .arg(path)
        .status()
        .map_err(|e| {
            eprintln!("Weft RPM authorization: {e}");
            RpmFailure::Authorization
        })?;
    if status.success() {
        Ok(())
    } else {
        eprintln!("Weft RPM installation: {status}");
        Err(RpmFailure::authorization_status(status.code()))
    }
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
    if !package.asset.name.ends_with(".deb") {
        return Err(invalid());
    }
    if !command("pkexec")
        .args(["/usr/bin/dpkg", "-i"])
        .arg(path)
        .status()?
        .success()
    {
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
            #[cfg(target_os = "linux")]
            rpm_url: None,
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
            size: Some(3),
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
    fn fallback_rejects_mixed_versions_and_ambiguous_files() {
        let hash = "a".repeat(64);
        let deb = format!("{hash}  Weft_1.0.0_amd64.deb\n");
        let rpm = format!("{hash}  Weft-1.0.0-1.x86_64.rpm\n");
        assert_eq!(
            from_checksums(&format!("{deb}{rpm}")).unwrap().tag_name,
            "v1.0.0"
        );
        assert!(from_checksums(&format!("{deb}{deb}")).is_err());
        assert!(from_checksums(&format!("{deb}{}", rpm.replace("1.0.0", "1.1.0"))).is_err());
        assert!(from_checksums("bad  Weft_1.0.0_x64-setup.exe").is_err());
        assert!(from_checksums(&format!("{hash}  Weft_1.0.0_../file")).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn manual_rpm_link_matches_the_exact_stable_release_asset() {
        let rpm = "Weft-1.0.1-1.x86_64.rpm";
        let mut latest = release("v1.0.1");
        assert!(latest.rpm_url_for(rpm).is_none());
        latest.assets.push(Asset {
            name: rpm.into(),
            size: None,
            digest: None,
        });
        assert_eq!(
            latest.rpm_url_for(rpm).unwrap().as_str(),
            format!("{DOWNLOAD}/v1.0.1/{rpm}")
        );
        assert!(latest.rpm_url_for("Weft_1.0.1_amd64.deb").is_none());
        latest.prerelease = true;
        assert!(latest.rpm_url_for(rpm).is_none());
        latest.prerelease = false;
        latest.tag_name = "v1.0.1/other".into();
        assert!(latest.rpm_url_for(rpm).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rpm_failure_explains_cancelled_and_unavailable_authorization() {
        assert_eq!(
            RpmFailure::authorization_status(Some(126)),
            RpmFailure::Cancelled
        );
        assert_eq!(
            RpmFailure::authorization_status(Some(127)),
            RpmFailure::Authorization
        );
        assert_eq!(
            RpmFailure::authorization_status(Some(1)),
            RpmFailure::Installation
        );
        assert_eq!(
            RpmFailure::authorization_status(None),
            RpmFailure::Installation
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rpm_authorization_failure_keeps_manual_download_available() {
        let url = url::Url::parse(&format!("{DOWNLOAD}/v1.0.1/Weft-1.0.1-1.x86_64.rpm")).unwrap();
        for code in [126, 127, 1] {
            let cause = RpmFailure::authorization_status(Some(code));
            let state = rpm_install_result(url.clone(), Err(cause));
            assert!(state.can_check());
            assert!(
                matches!(state, State::RpmFallback(link, reason) if link == url && reason == cause)
            );
        }
        assert!(matches!(rpm_install_result(url, Ok(())), State::Installed));
    }

    #[test]
    #[ignore = "downloads a real installer without executing it"]
    fn verify_published_update() {
        let release = latest_release().unwrap();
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
