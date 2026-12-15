use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use eframe::egui;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

mod install;
use install::{InstallKind, InstallScope, detect_current_install};
pub use install::{
    LaunchMode, cleanup_after_start, detect_launch_mode, helper_mode, install_after_exit,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/TheRaven815/xscreen/releases/latest";
pub const RELEASES: &str = "https://github.com/TheRaven815/xscreen/releases";
const EXE: &str = "xscreen-windows-x64.exe";
const SETUP_EXE: &str = "xscreen-windows-x64-setup.exe";
const CHECKSUM: &str = "SHA256SUMS.txt";
const MAX_EXE: u64 = 64 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 4096;
const STAGE_PREFIX: &str = ".xscreen-update-";
const STAGE_SUFFIX_LEN: usize = 12;
const PAYLOAD: &str = "download.exe";
const SETUP_PAYLOAD: &str = "setup.exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u16, u16, u16);

impl Version {
    fn parse(s: &str) -> Option<Self> {
        fn part(s: &str) -> Option<u16> {
            if !s.is_empty()
                && s.bytes().all(|b| b.is_ascii_digit())
                && (s == "0" || !s.starts_with('0'))
            {
                s.parse().ok()
            } else {
                None
            }
        }
        let mut parts = s.split('.');
        let v = Self(
            part(parts.next()?)?,
            part(parts.next()?)?,
            part(parts.next()?)?,
        );
        parts.next().is_none().then_some(v)
    }
}

#[derive(Clone, Debug)]
pub struct Release {
    tag: String,
    bytes: u64,
    setup_bytes: Option<u64>,
}

impl Release {
    pub fn tag(&self) -> &str {
        &self.tag
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn notes_url(&self) -> String {
        format!("{RELEASES}/tag/{}", self.tag)
    }

    fn asset_url(&self, name: &str) -> String {
        format!("{RELEASES}/download/{}/{name}", self.tag)
    }

    #[cfg(test)]
    pub(crate) fn for_test(tag: &str, bytes: u64) -> Self {
        Self {
            tag: tag.into(),
            bytes,
            setup_bytes: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DownloadProgress {
    downloaded: Arc<AtomicU64>,
    total: u64,
}

impl DownloadProgress {
    pub fn new(total: u64) -> Self {
        Self {
            downloaded: Arc::new(AtomicU64::new(0)),
            total,
        }
    }

    pub fn downloaded(&self) -> u64 {
        self.downloaded.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded() as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }

    #[cfg(test)]
    pub(crate) fn set_downloaded(&self, bytes: u64) {
        self.downloaded.store(bytes, Ordering::Relaxed);
    }
}

#[derive(Deserialize)]
struct FeedRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<FeedAsset>,
}

#[derive(Deserialize)]
struct FeedAsset {
    name: String,
    size: u64,
    state: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Network,
    RateLimited,
    Release,
    Integrity,
    Storage,
    PermissionDenied,
    Worker,
}

pub(crate) enum Checked {
    NoRelease,
    Current,
    Available(Release),
}

pub(crate) enum StagedKind {
    Portable {
        target: PathBuf,
        sha256: String,
    },
    Setup {
        target: PathBuf,
        scope: InstallScope,
        install_dir: PathBuf,
    },
}

pub struct Staged {
    dir: TempDir,
    kind: StagedKind,
    release: Release,
}

impl Staged {
    pub fn release(&self) -> &Release {
        &self.release
    }
}

type Job<T> = mpsc::Receiver<Result<T, Failure>>;

#[derive(Default)]
pub enum Updater {
    #[default]
    Idle,
    Checking(Job<Checked>),
    NoRelease,
    Current,
    CheckFailed(Failure),
    Available(Release, Option<Failure>),
    Downloading(Release, DownloadProgress, Job<Staged>),
    Ready(Staged),
}

impl Updater {
    pub fn check(&mut self, ctx: &egui::Context) {
        if matches!(
            self,
            Self::Checking(_) | Self::Downloading(_, _, _) | Self::Ready(_)
        ) {
            return;
        }
        *self = match background(ctx, check) {
            Ok(job) => Self::Checking(job),
            Err(failure) => Self::CheckFailed(failure),
        };
    }

    pub fn download(&mut self, ctx: &egui::Context) {
        let Self::Available(release, _) = self else {
            return;
        };
        let candidate = release.clone();
        let install_kind = detect_current_install();
        let total = match (&install_kind, release.setup_bytes) {
            (InstallKind::Setup { .. }, Some(setup_bytes)) => setup_bytes,
            _ => release.bytes,
        };
        let progress = DownloadProgress::new(total);
        let counter = Arc::clone(&progress.downloaded);
        let repaint_ctx = ctx.clone();
        match background(ctx, move || {
            download(candidate, install_kind, counter, repaint_ctx)
        }) {
            Ok(job) => *self = Self::Downloading(release.clone(), progress, job),
            Err(failure) => *self = Self::Available(release.clone(), Some(failure)),
        }
    }

    pub fn take_ready(&mut self) -> Option<Staged> {
        if !matches!(self, Self::Ready(_)) {
            return None;
        }
        match std::mem::take(self) {
            Self::Ready(staged) => Some(staged),
            _ => unreachable!(),
        }
    }

    pub fn cancel_ready(&mut self) {
        if let Self::Ready(staged) = self {
            *self = Self::Available(staged.release().clone(), None);
        }
    }

    pub fn poll(&mut self) {
        fn receive<T>(job: &Job<T>) -> Option<Result<T, Failure>> {
            match job.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(Failure::Worker)),
            }
        }
        let next = match self {
            Self::Checking(job) => receive(job).map(|result| match result {
                Ok(Checked::NoRelease) => Self::NoRelease,
                Ok(Checked::Current) => Self::Current,
                Ok(Checked::Available(release)) => Self::Available(release, None),
                Err(failure) => Self::CheckFailed(failure),
            }),
            Self::Downloading(release, _, job) => receive(job).map(|result| match result {
                Ok(staged) => Self::Ready(staged),
                Err(failure) => Self::Available(release.clone(), Some(failure)),
            }),
            _ => None,
        };
        if let Some(next) = next {
            *self = next;
        }
    }
}

fn background<T: Send + 'static>(
    ctx: &egui::Context,
    task: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<Job<T>, Failure> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::Builder::new()
        .name("xscreen-update".into())
        .spawn(move || {
            let _ = tx.send(task());
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        })
        .map_err(|error| {
            tracing::error!(%error, "update thread could not start");
            Failure::Worker
        })?;
    Ok(rx)
}

fn agent(timeout: u64, redirects: u32) -> Agent {
    Agent::config_builder()
        .https_only(true)
        .http_status_as_error(false)
        .max_redirects(redirects)
        .timeout_global(Some(Duration::from_secs(timeout)))
        .user_agent("xscreen-updater")
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

fn get(
    agent: &Agent,
    url: &str,
    accept: &str,
) -> Result<ureq::http::Response<ureq::Body>, Failure> {
    agent
        .get(url)
        .header("Accept", accept)
        .call()
        .map_err(|error| {
            // Do not log signed asset URLs or proxy details.
            tracing::error!(kind = ?std::mem::discriminant(&error), "update HTTP request failed");
            Failure::Network
        })
}

fn http_failure(status: u16) -> Failure {
    tracing::error!(status, "unexpected update HTTP response");
    match status {
        403 | 429 => Failure::RateLimited,
        404 | 410 => Failure::Release,
        _ => Failure::Network,
    }
}

fn bounded_body(mut reader: impl Read, max: u64) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    (&mut reader)
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Network)?;
    if bytes.len() as u64 > max {
        return Err(Failure::Release);
    }
    Ok(bytes)
}

fn check() -> Result<Checked, Failure> {
    let response = get(&agent(15, 0), LATEST, "application/vnd.github+json")?;
    match response.status().as_u16() {
        200 => {
            let bytes = bounded_body(response.into_body().into_reader(), 1024 * 1024)?;
            parse_release(
                &bytes,
                Version::parse(CURRENT_VERSION).ok_or(Failure::Release)?,
            )
        }
        404 => Ok(Checked::NoRelease),
        status => Err(http_failure(status)),
    }
}

fn parse_release(bytes: &[u8], current: Version) -> Result<Checked, Failure> {
    let feed: FeedRelease = serde_json::from_slice(bytes).map_err(|_| Failure::Release)?;
    if feed.draft || feed.prerelease {
        return Ok(Checked::NoRelease);
    }
    let version = feed
        .tag_name
        .strip_prefix('v')
        .and_then(Version::parse)
        .ok_or(Failure::Release)?;
    if version <= current {
        return Ok(Checked::Current);
    }

    let size = |name, max| {
        let mut assets = feed.assets.iter().filter(|a| a.name == name);
        let asset = assets.next().ok_or(Failure::Release)?;
        if assets.next().is_some() || asset.state != "uploaded" || !(1..=max).contains(&asset.size)
        {
            return Err(Failure::Release);
        }
        Ok(asset.size)
    };
    let optional_size = |name, max| {
        let mut assets = feed.assets.iter().filter(|a| a.name == name);
        let Some(asset) = assets.next() else {
            return Ok(None);
        };
        if assets.next().is_some() || asset.state != "uploaded" || !(1..=max).contains(&asset.size)
        {
            return Err(Failure::Release);
        }
        Ok(Some(asset.size))
    };
    let bytes = size(EXE, MAX_EXE)?;
    size(CHECKSUM, MAX_CHECKSUM)?;
    let setup_bytes = optional_size(SETUP_EXE, MAX_EXE)?;
    Ok(Checked::Available(Release {
        tag: feed.tag_name,
        bytes,
        setup_bytes,
    }))
}

fn asset(agent: &Agent, release: &Release, name: &str) -> Result<impl Read + use<>, Failure> {
    let response = get(agent, &release.asset_url(name), "application/octet-stream")?;
    match response.status().as_u16() {
        200 => Ok(response.into_body().into_reader()),
        status => Err(http_failure(status)),
    }
}

fn parse_checksum(bytes: &[u8], asset_name: &str) -> Result<String, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Integrity)?;
    let mut sums = text.lines().filter_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim_start();
        (name == asset_name || name.strip_prefix('*') == Some(asset_name)).then_some(hash)
    });
    let hash = sums.next().ok_or(Failure::Integrity)?;
    if sums.next().is_some() || !is_sha256(hash) {
        return Err(Failure::Integrity);
    }
    Ok(hash.to_ascii_lowercase())
}

fn is_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn storage(error: io::Error) -> Failure {
    tracing::error!(%error, "update staging failed");
    if error.kind() == io::ErrorKind::PermissionDenied {
        Failure::PermissionDenied
    } else {
        Failure::Storage
    }
}

fn download(
    release: Release,
    install_kind: InstallKind,
    progress: Arc<AtomicU64>,
    ctx: egui::Context,
) -> Result<Staged, Failure> {
    let target = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(storage)?;

    let (dir, asset_name, payload_name, expected_bytes, arch, setup_target) =
        match (install_kind, release.setup_bytes) {
            (
                InstallKind::Setup {
                    scope,
                    dir: install_dir,
                },
                Some(setup_bytes),
            ) => {
                // Stage the installer in user TEMP so updates work even for Program Files installs.
                let stage_dir = tempfile::Builder::new()
                    .prefix(STAGE_PREFIX)
                    .rand_bytes(STAGE_SUFFIX_LEN)
                    .tempdir_in(std::env::temp_dir())
                    .map_err(storage)?;
                (
                    stage_dir,
                    SETUP_EXE,
                    SETUP_PAYLOAD,
                    setup_bytes,
                    PeArch::AnyWindowsExecutable,
                    Some((scope, install_dir)),
                )
            }
            _ => {
                let folder = target.parent().ok_or(Failure::Storage)?;
                // Same volume as the running binary, so install can replace it with one rename.
                let stage_dir = tempfile::Builder::new()
                    .prefix(STAGE_PREFIX)
                    .rand_bytes(STAGE_SUFFIX_LEN)
                    .tempdir_in(folder)
                    .map_err(storage)?;
                (
                    stage_dir,
                    EXE,
                    PAYLOAD,
                    release.bytes,
                    PeArch::X64Only,
                    None,
                )
            }
        };

    let agent = agent(90, 4);
    let checksum = asset(&agent, &release, CHECKSUM)?;
    let sha256 = parse_checksum(&bounded_body(checksum, MAX_CHECKSUM)?, asset_name)?;
    let mut source = asset(&agent, &release, asset_name)?;
    let mut dest = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(dir.path().join(payload_name))
        .map_err(storage)?;
    let mut last_repaint = Instant::now() - Duration::from_millis(100);
    write_verified(
        &mut source,
        &mut dest,
        expected_bytes,
        &sha256,
        arch,
        |bytes| {
            progress.store(bytes, Ordering::Relaxed);
            if bytes >= expected_bytes || last_repaint.elapsed() >= Duration::from_millis(40) {
                last_repaint = Instant::now();
                ctx.request_repaint();
            }
        },
    )?;

    let kind = match setup_target {
        Some((scope, install_dir)) => StagedKind::Setup {
            target,
            scope,
            install_dir,
        },
        None => StagedKind::Portable { target, sha256 },
    };
    Ok(Staged { dir, kind, release })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeArch {
    X64Only,
    AnyWindowsExecutable,
}

fn write_verified(
    mut source: impl Read,
    dest: &mut File,
    size: u64,
    expected: &str,
    arch: PeArch,
    mut on_progress: impl FnMut(u64),
) -> Result<(), Failure> {
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut buf = [0; 32 * 1024];
    loop {
        let n = source.read(&mut buf).map_err(|_| Failure::Network)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > size {
            return Err(Failure::Integrity);
        }
        hash.update(&buf[..n]);
        dest.write_all(&buf[..n]).map_err(storage)?;
        on_progress(bytes);
    }
    if bytes != size || format!("{:x}", hash.finalize()) != expected {
        return Err(Failure::Integrity);
    }
    if !is_windows_pe_exe(dest, bytes, arch).map_err(storage)? {
        return Err(Failure::Integrity);
    }
    dest.sync_all().map_err(storage)
}

fn is_windows_x64_exe(file: &mut (impl Read + Seek), len: u64) -> io::Result<bool> {
    is_windows_pe_exe(file, len, PeArch::X64Only)
}

fn is_windows_pe_exe(file: &mut (impl Read + Seek), len: u64, arch: PeArch) -> io::Result<bool> {
    let mut dos = [0; 64];
    if len < dos.len() as u64 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut dos)?;
    let pe = u32::from_le_bytes(dos[60..64].try_into().unwrap()) as u64;
    if &dos[..2] != b"MZ" || pe < 64 || pe + 26 > len {
        return Ok(false);
    }
    let mut header = [0; 26];
    file.seek(SeekFrom::Start(pe))?;
    file.read_exact(&mut header)?;
    let flags = u16::from_le_bytes([header[22], header[23]]);
    let is_exe = &header[..4] == b"PE\0\0" && flags & 0x2002 == 0x0002;
    let is_x64 = header[4..6] == [0x64, 0x86] && header[24..26] == [0x0b, 0x02];
    let is_x86 = header[4..6] == [0x4c, 0x01] && header[24..26] == [0x0b, 0x01];
    Ok(match arch {
        PeArch::X64Only => is_exe && is_x64,
        PeArch::AnyWindowsExecutable => is_exe && (is_x64 || is_x86),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn feed(tag: &str) -> serde_json::Value {
        json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": EXE, "size": 1024, "state": "uploaded", "browser_download_url": "https://other.invalid/payload.exe"},
                {"name": CHECKSUM, "size": 90, "state": "uploaded"}
            ]
        })
    }

    fn classify(feed: serde_json::Value) -> Result<Checked, Failure> {
        parse_release(&serde_json::to_vec(&feed).unwrap(), Version(0, 2, 0))
    }

    #[test]
    #[ignore = "contacts the public GitHub Release API"]
    fn live_release_feed() {
        match check().expect("GitHub Release API request failed") {
            Checked::NoRelease => eprintln!("No stable GitHub release yet."),
            Checked::Current => eprintln!("Installed version is current."),
            Checked::Available(release) => eprintln!("Available: {}", release.tag()),
        }
    }

    #[test]
    fn release_tags_compare_numerically_and_cannot_choose_download_hosts() {
        assert!(matches!(classify(feed("v0.2.0")), Ok(Checked::Current)));
        assert!(matches!(classify(feed("v0.1.99")), Ok(Checked::Current)));
        let Ok(Checked::Available(release)) = classify(feed("v0.10.0")) else {
            panic!("expected newer release");
        };
        assert_eq!(release.tag(), "v0.10.0");
        assert_eq!(release.bytes, 1024);
        assert_eq!(release.setup_bytes, None);
        assert_eq!(
            release.asset_url(EXE),
            format!("{RELEASES}/download/v0.10.0/{EXE}")
        );
        for tag in [
            "V1.0.0",
            "v1.0",
            "v1.0.0-rc.1",
            "v1.00.0",
            "v65536.0.0",
            "v1.0.0/other",
        ] {
            assert!(
                matches!(classify(feed(tag)), Err(Failure::Release)),
                "{tag}"
            );
        }
    }

    #[test]
    fn refuses_drafts_prereleases_and_incomplete_packages() {
        for field in ["draft", "prerelease"] {
            let mut f = feed("v1.0.0");
            f[field] = json!(true);
            assert!(matches!(classify(f), Ok(Checked::NoRelease)));
        }
        let mut f = feed("v1.0.0");
        f["assets"][0]["size"] = json!(MAX_EXE + 1);
        assert!(matches!(classify(f), Err(Failure::Release)));
        let mut f = feed("v1.0.0");
        f["assets"][1]["name"] = json!(EXE);
        assert!(matches!(classify(f), Err(Failure::Release)));
        let mut f = feed("v1.0.0");
        f["assets"][0]["state"] = json!("starter");
        assert!(matches!(classify(f), Err(Failure::Release)));
    }

    #[test]
    fn parses_optional_setup_asset_and_rejects_invalid_setup_entries() {
        let mut f = feed("v0.4.0");
        f["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": SETUP_EXE, "size": 4096, "state": "uploaded"}));
        let Ok(Checked::Available(release)) = classify(f.clone()) else {
            panic!("expected newer release with setup");
        };
        assert_eq!(release.bytes, 1024);
        assert_eq!(release.setup_bytes, Some(4096));

        f["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": SETUP_EXE, "size": 4096, "state": "uploaded"}));
        assert!(matches!(classify(f), Err(Failure::Release)));
    }

    #[test]
    fn checksum_must_identify_exactly_one_matching_asset() {
        let hash = "AF".repeat(32);
        let setup_hash = "BC".repeat(32);
        let line = format!("{hash}  {EXE}\r\n");
        let combined = format!("{hash}  {EXE}\n{setup_hash}  {SETUP_EXE}\n");
        assert_eq!(
            parse_checksum(line.as_bytes(), EXE),
            Ok(hash.to_lowercase())
        );
        assert_eq!(
            parse_checksum(combined.as_bytes(), EXE),
            Ok(hash.to_lowercase())
        );
        assert_eq!(
            parse_checksum(combined.as_bytes(), SETUP_EXE),
            Ok(setup_hash.to_lowercase())
        );
        for bad in [
            format!("{line}{line}"),
            format!("{hash}  renamed.exe\n"),
            format!("{}  {EXE}\n", "Z".repeat(64)),
        ] {
            assert_eq!(parse_checksum(bad.as_bytes(), EXE), Err(Failure::Integrity));
        }
    }

    #[test]
    fn rejects_wrong_hash_size_and_architecture_before_staging() {
        let mut exe = [0u8; 128];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 64;
        exe[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        exe[86] = 2;
        exe[88..90].copy_from_slice(&[0x0b, 0x02]);
        let verify = |data: &[u8], len, hash: &str, arch: PeArch| {
            let mut reported = Vec::new();
            let res = write_verified(
                data,
                &mut tempfile::tempfile().unwrap(),
                len,
                hash,
                arch,
                |n| {
                    reported.push(n);
                },
            );
            (res, reported)
        };
        let hash = format!("{:x}", Sha256::digest(exe));
        let (res, reported) = verify(&exe, 128, &hash, PeArch::X64Only);
        assert_eq!(res, Ok(()));
        assert_eq!(reported.last().copied(), Some(128));
        assert_eq!(
            verify(&exe, 127, &hash, PeArch::X64Only).0,
            Err(Failure::Integrity)
        );
        assert_eq!(
            verify(&exe, 129, &hash, PeArch::X64Only).0,
            Err(Failure::Integrity)
        );
        assert_eq!(
            verify(&exe, 128, &"0".repeat(64), PeArch::X64Only).0,
            Err(Failure::Integrity)
        );
        // x86 PE32 (such as Inno Setup bootstrapper): rejected for portable x64, accepted for setup.
        exe[68..70].copy_from_slice(&[0x4c, 0x01]);
        exe[88..90].copy_from_slice(&[0x0b, 0x01]);
        let x86_hash = format!("{:x}", Sha256::digest(exe));
        assert_eq!(
            verify(&exe, 128, &x86_hash, PeArch::X64Only).0,
            Err(Failure::Integrity)
        );
        assert_eq!(
            verify(&exe, 128, &x86_hash, PeArch::AnyWindowsExecutable).0,
            Ok(())
        );
        // DLL flag must still be rejected for setup payloads.
        exe[86..88].copy_from_slice(&0x2002u16.to_le_bytes());
        let dll_hash = format!("{:x}", Sha256::digest(exe));
        assert_eq!(
            verify(&exe, 128, &dll_hash, PeArch::AnyWindowsExecutable).0,
            Err(Failure::Integrity)
        );
    }

    #[test]
    fn storage_distinguishes_permission_denied_from_other_io_errors() {
        assert_eq!(
            storage(io::Error::new(io::ErrorKind::PermissionDenied, "denied")),
            Failure::PermissionDenied
        );
        assert_eq!(
            storage(io::Error::other("disk full")),
            Failure::Storage
        );
    }

    #[test]
    fn download_progress_tracks_bytes_and_clamps_fraction() {
        let progress = DownloadProgress::new(1000);
        assert_eq!(progress.downloaded(), 0);
        assert_eq!(progress.total(), 1000);
        assert_eq!(progress.fraction(), 0.0);
        progress.set_downloaded(250);
        assert!((progress.fraction() - 0.25).abs() < 1e-6);
        progress.set_downloaded(1500);
        assert_eq!(progress.fraction(), 1.0);
        assert_eq!(DownloadProgress::new(0).fraction(), 0.0);
    }
}
