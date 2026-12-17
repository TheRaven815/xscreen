use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, RRF_RT_REG_SZ, RegCloseKey,
    RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, PCWSTR, w};

use crate::i18n::{Lang, Strings};

use super::{
    EXE, MAX_EXE, PAYLOAD, SETUP_EXE, SETUP_PAYLOAD, STAGE_PREFIX, STAGE_SUFFIX_LEN, Staged,
    StagedKind,
};
use super::{is_sha256, is_windows_x64_exe};

const APPLY: &str = "--xscreen-apply-update";
const CLEANUP: &str = "--xscreen-cleanup-update";
const ROLLBACK: &str = "--xscreen-update-failed";
const HELPER: &str = "xscreen-update-helper.exe";
const BACKUP: &str = "previous.exe";
const UNINSTALLER: &str = "unins000.exe";
const INSTALLER_UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C6E9F2B-3D4A-4A5E-9B81-4F2C8E1D6A03}_is1";
const REPARSE_POINT: u32 = 0x400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallScope {
    CurrentUser,
    AllUsers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstallKind {
    Portable,
    Setup { scope: InstallScope, dir: PathBuf },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Manual,
    Autostart,
    Updated,
    UpdateRollback,
}

pub(crate) fn detect_current_install() -> InstallKind {
    let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize) else {
        return InstallKind::Portable;
    };
    detect_install_kind(&exe, query_install_location)
}

fn detect_install_kind(
    exe: &Path,
    lookup: impl Fn(InstallScope) -> Option<String>,
) -> InstallKind {
    let Some(folder) = exe.parent() else {
        return InstallKind::Portable;
    };
    if !regular_file(&folder.join(UNINSTALLER)).unwrap_or(false) {
        return InstallKind::Portable;
    }
    let normalized_folder = canonical_normalized_dir(folder);
    for scope in [InstallScope::CurrentUser, InstallScope::AllUsers] {
        if let Some(location) = lookup(scope)
            && !location.trim().is_empty()
            && canonical_normalized_dir(Path::new(&location)) == normalized_folder
        {
            return InstallKind::Setup {
                scope,
                dir: strip_verbatim_prefix(folder),
            };
        }
    }
    InstallKind::Portable
}

fn query_install_location(scope: InstallScope) -> Option<String> {
    let root = match scope {
        InstallScope::CurrentUser => HKEY_CURRENT_USER,
        InstallScope::AllUsers => HKEY_LOCAL_MACHINE,
    };
    let subkey: Vec<u16> = INSTALLER_UNINSTALL_KEY
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let value_name: Vec<u16> = "InstallLocation".encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut key = Default::default();
        if RegOpenKeyExW(
            root,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return None;
        }
        let mut kind = Default::default();
        let mut bytes = 0u32;
        let query_len = RegGetValueW(
            key,
            None,
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_SZ,
            Some(&mut kind),
            None,
            Some(&mut bytes),
        );
        let value = if query_len.is_ok() && bytes >= 2 {
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
            if RegGetValueW(
                key,
                None,
                PCWSTR(value_name.as_ptr()),
                RRF_RT_REG_SZ,
                Some(&mut kind),
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
            .is_ok()
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                Some(String::from_utf16_lossy(&buf[..len]))
            } else {
                None
            }
        } else {
            None
        };
        let _ = RegCloseKey(key);
        value
    }
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

fn canonical_normalized_dir(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_dir(&resolved)
}

fn normalize_dir(path: &Path) -> String {
    let stripped = strip_verbatim_prefix(path);
    let mut s = stripped.to_string_lossy().replace('/', "\\");
    while s.ends_with('\\') && !(s.len() == 3 && s.as_bytes()[1] == b':') {
        s.pop();
    }
    s.to_lowercase()
}

fn setup_update_args(
    scope: InstallScope,
    install_dir: &Path,
    lang: Lang,
    stage: &OsStr,
) -> Vec<OsString> {
    let scope_arg = match scope {
        InstallScope::CurrentUser => "/CURRENTUSER",
        InstallScope::AllUsers => "/ALLUSERS",
    };
    let lang_arg = match lang {
        Lang::En => "/LANG=english",
        Lang::Tr => "/LANG=turkish",
    };
    let mut dir_arg = OsString::from("/DIR=");
    dir_arg.push(strip_verbatim_prefix(install_dir));
    let mut stage_arg = OsString::from("/XSCREEN_STAGE=");
    stage_arg.push(stage);
    vec![
        OsString::from("/SP-"),
        OsString::from("/SILENT"),
        OsString::from("/SUPPRESSMSGBOXES"),
        OsString::from("/NORESTART"),
        OsString::from("/CLOSEAPPLICATIONS"),
        OsString::from(scope_arg),
        OsString::from(lang_arg),
        dir_arg,
        stage_arg,
    ]
}

pub fn detect_launch_mode() -> LaunchMode {
    launch_mode_from_args(std::env::args_os().skip(1))
}

pub(crate) fn launch_mode_from_args<I, S>(args: I) -> LaunchMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args
        .into_iter()
        .map(|s| s.as_ref().to_os_string())
        .collect();
    if args.iter().any(|a| a.as_os_str() == OsStr::new(ROLLBACK)) {
        return LaunchMode::UpdateRollback;
    }
    if args
        .iter()
        .any(|a| a.as_os_str() == OsStr::new(crate::startup::AUTOSTART_ARG))
    {
        return LaunchMode::Autostart;
    }
    if args.first().map(OsString::as_os_str) == Some(OsStr::new(CLEANUP))
        && args.get(1).is_some_and(|name| stage_name(name))
    {
        return LaunchMode::Updated;
    }
    LaunchMode::Manual
}

pub fn install_after_exit(staged: Staged, lang: Lang) {
    match staged.kind {
        StagedKind::Portable { target, sha256 } => {
            let helper = staged.dir.path().join(HELPER);
            let result = (|| {
                let target_name = target.file_name().ok_or_else(invalid_stage)?;
                let mut copy = File::create_new(&helper)?;
                io::copy(&mut File::open(&target)?, &mut copy)?;
                copy.sync_all()?;
                drop(copy);
                Command::new(&helper)
                    .arg(APPLY)
                    .arg(target_name)
                    .arg(&sha256)
                    .arg(lang.code())
                    .spawn()?;
                Ok::<_, io::Error>(())
            })();
            match result {
                Ok(()) => {
                    // The restarted app owns cleanup from here.
                    let _ = staged.dir.keep();
                }
                Err(error) => {
                    tracing::error!(%error, "update helper could not start");
                    show_failure(lang, None, None);
                    let _ = Command::new(&target).arg(ROLLBACK).spawn();
                }
            }
        }
        StagedKind::Setup {
            target,
            scope,
            install_dir,
        } => {
            let setup = staged.dir.path().join(SETUP_PAYLOAD);
            let result = (|| {
                let stage = staged
                    .dir
                    .path()
                    .file_name()
                    .filter(|name| stage_name(name))
                    .ok_or_else(invalid_stage)?;
                if !regular_file(&setup)? {
                    return Err(invalid_stage());
                }
                Command::new(&setup)
                    .args(setup_update_args(scope, &install_dir, lang, stage))
                    .spawn()?;
                Ok::<_, io::Error>(())
            })();
            match result {
                Ok(()) => {
                    // Inno Setup relaunches xscreen with --xscreen-cleanup-update to remove the temp stage.
                    let _ = staged.dir.keep();
                }
                Err(error) => {
                    tracing::error!(%error, "update installer could not start");
                    show_setup_failure(lang, Some(&error));
                    let _ = Command::new(&target).arg(ROLLBACK).spawn();
                }
            }
        }
    }
}

pub fn helper_mode() -> Option<bool> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(APPLY)) {
        return None;
    }
    let Ok([name, hash, lang]): Result<[OsString; 3], _> = args.collect::<Vec<_>>().try_into()
    else {
        return Some(false);
    };
    let lang = Lang::from_code(&lang.to_string_lossy());
    let result = helper_paths(&name).and_then(|(stage, target)| {
        let hash = hash
            .to_str()
            .filter(|s| is_sha256(s))
            .ok_or_else(invalid_stage)?;
        match replace_and_restart(&stage, &target, hash) {
            Ok(()) => Ok(()),
            Err(failure) => {
                show_failure(lang, Some(&failure.error), failure.backup.as_deref());
                if failure.backup.is_none() {
                    let _ = restart_after_failure(&stage, &target);
                }
                Err(failure.error)
            }
        }
    });
    Some(result.is_ok())
}

fn helper_paths(name: &OsStr) -> io::Result<(PathBuf, PathBuf)> {
    let helper = std::env::current_exe()?.canonicalize()?;
    if helper.file_name() != Some(OsStr::new(HELPER)) || !single_name(name) {
        return Err(invalid_stage());
    }
    let stage = helper.parent().ok_or_else(invalid_stage)?;
    if !is_stage_dir(stage) {
        return Err(invalid_stage());
    }
    let target = stage.parent().ok_or_else(invalid_stage)?.join(name);
    if !regular_file(&target)? {
        return Err(invalid_stage());
    }
    Ok((stage.to_owned(), target))
}

#[derive(Debug)]
struct InstallFailure {
    error: io::Error,
    backup: Option<PathBuf>,
}

impl From<io::Error> for InstallFailure {
    fn from(error: io::Error) -> Self {
        Self {
            error,
            backup: None,
        }
    }
}

fn replace_and_restart(stage: &Path, target: &Path, hash: &str) -> Result<(), InstallFailure> {
    let payload = stage.join(PAYLOAD);
    if !regular_file(&payload)? {
        return Err(invalid_stage().into());
    }
    // Recheck on disk after handing off to a separate process.
    let mut file = File::open(&payload)?;
    let len = file.metadata()?.len();
    if len > MAX_EXE || !is_windows_x64_exe(&mut file, len)? {
        return Err(invalid_stage().into());
    }
    file.rewind()?;
    let mut digest = Sha256::new();
    io::copy(&mut (&mut file).take(MAX_EXE + 1), &mut digest)?;
    if format!("{:x}", digest.finalize()) != hash {
        return Err(invalid_stage().into());
    }
    drop(file);

    replace_executable(stage, target, || restart(stage, target))
}

fn replace_executable(
    stage: &Path,
    target: &Path,
    start_new: impl FnOnce() -> io::Result<()>,
) -> Result<(), InstallFailure> {
    let backup = stage.join(BACKUP);
    // Keep the original name intact until both the new file and backup are complete.
    let mut source = File::open(target)?;
    let mut saved = File::create_new(&backup)?;
    io::copy(&mut source, &mut saved)?;
    saved.flush()?;
    saved.sync_all()?;
    drop((source, saved));
    retry_rename(&stage.join(PAYLOAD), target)?;

    if let Err(error) = start_new() {
        let backup = retry_rename(&backup, target).err().map(|_| backup);
        return Err(InstallFailure { error, backup });
    }
    Ok(())
}

fn retry_rename(source: &Path, target: &Path) -> io::Result<()> {
    // The old PE can remain locked briefly while Windows tears down the old process.
    let start = Instant::now();
    loop {
        match fs::rename(source, target) {
            Err(e)
                if matches!(e.raw_os_error(), Some(5 | 32 | 33))
                    && start.elapsed() < Duration::from_secs(4) =>
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

fn restart(stage: &Path, target: &Path) -> io::Result<()> {
    Command::new(target)
        .arg(CLEANUP)
        .arg(stage.file_name().ok_or_else(invalid_stage)?)
        .spawn()?;
    Ok(())
}

fn restart_after_failure(stage: &Path, target: &Path) -> io::Result<()> {
    Command::new(target)
        .arg(CLEANUP)
        .arg(stage.file_name().ok_or_else(invalid_stage)?)
        .arg(ROLLBACK)
        .spawn()?;
    Ok(())
}

fn cleanup_stage_dir(stage: PathBuf, wait_file: &'static str, max_attempts: usize) {
    let _ = std::thread::Builder::new()
        .name("xscreen-update-cleanup".into())
        .spawn(move || {
            for _ in 0..max_attempts {
                let result = fs::remove_file(stage.join(wait_file));
                if result.is_ok() || result.is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
                    // Never recursively delete a directory passed via the command line.
                    let _ = fs::remove_file(stage.join(HELPER));
                    let _ = fs::remove_file(stage.join(BACKUP));
                    let _ = fs::remove_file(stage.join(PAYLOAD));
                    let _ = fs::remove_file(stage.join(SETUP_PAYLOAD));
                    let _ = fs::remove_dir(stage);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
}

fn sweep_stale_stages(folder: &Path, active_stage: Option<&OsStr>) {
    if let Ok(entries) = fs::read_dir(folder) {
        let cutoff = std::time::SystemTime::now()
            .checked_sub(Duration::from_secs(3600))
            .unwrap_or(std::time::UNIX_EPOCH);
        for entry in entries.flatten() {
            let name = entry.file_name();
            if active_stage == Some(name.as_os_str()) || !stage_name(&name) {
                continue;
            }
            let path = entry.path();
            if !is_stage_dir(&path) {
                continue;
            }
            let is_stale = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|mtime| mtime <= cutoff);
            if is_stale {
                let _ = fs::remove_file(path.join(HELPER));
                let _ = fs::remove_file(path.join(BACKUP));
                let _ = fs::remove_file(path.join(PAYLOAD));
                let _ = fs::remove_file(path.join(SETUP_PAYLOAD));
                let _ = fs::remove_dir(path);
            }
        }
    }
}

pub fn cleanup_after_start() {
    let mut args = std::env::args_os().skip(1);
    let active_stage = if args.next().as_deref() == Some(OsStr::new(CLEANUP)) {
        args.next().filter(|name| stage_name(name))
    } else {
        None
    };
    let exe_folder = std::env::current_exe()
        .and_then(fs::canonicalize)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let temp_folder = std::env::temp_dir();

    if let Some(name) = active_stage.as_ref() {
        if let Some(folder) = exe_folder.as_deref() {
            let stage = folder.join(name);
            if is_stage_dir(&stage) {
                cleanup_stage_dir(stage, HELPER, 50);
            }
        }
        let temp_stage = temp_folder.join(name);
        if is_stage_dir(&temp_stage) {
            cleanup_stage_dir(temp_stage, SETUP_PAYLOAD, 150);
        }
    }

    // Sweep orphaned staging directories left behind by interrupted/crashed updates (>1 hour old).
    if let Some(folder) = exe_folder.as_deref() {
        sweep_stale_stages(folder, active_stage.as_deref());
        if canonical_normalized_dir(folder) != canonical_normalized_dir(&temp_folder) {
            sweep_stale_stages(&temp_folder, active_stage.as_deref());
        }
    } else {
        sweep_stale_stages(&temp_folder, active_stage.as_deref());
    }
}

fn single_name(name: &OsStr) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(part)) if part == name)
        && components.next().is_none()
        && !name.encode_wide().any(|ch| ch == u16::from(b':'))
}

fn stage_name(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|s| s.strip_prefix(STAGE_PREFIX))
        .is_some_and(|s| {
            s.len() == STAGE_SUFFIX_LEN && s.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

fn is_stage_dir(path: &Path) -> bool {
    path.file_name().is_some_and(stage_name)
        && fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE_POINT == 0)
}

fn regular_file(path: &Path) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    Ok(meta.is_file() && meta.file_attributes() & REPARSE_POINT == 0)
}

fn invalid_stage() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid XScreen update staging data",
    )
}

fn show_failure(lang: Lang, error: Option<&io::Error>, backup: Option<&Path>) {
    let s = Strings::new(lang);
    let mut message = s.update_install_failed(EXE);
    if let Some(backup) = backup {
        message.push_str(&s.update_backup_path(&backup.display().to_string()));
    }
    if let Some(code) = error.and_then(io::Error::raw_os_error) {
        message.push_str(&format!("\n\nWindows: {code}"));
    }
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("XScreen"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn show_setup_failure(lang: Lang, error: Option<&io::Error>) {
    let s = Strings::new(lang);
    let mut message = s.update_setup_failed(SETUP_EXE);
    if let Some(code) = error.and_then(io::Error::raw_os_error) {
        message.push_str(&format!("\n\nWindows: {code}"));
    }
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("XScreen"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
        let parent = tempfile::tempdir().unwrap();
        let stage = tempfile::Builder::new()
            .prefix(STAGE_PREFIX)
            .rand_bytes(STAGE_SUFFIX_LEN)
            .tempdir_in(parent.path())
            .unwrap();
        let target = parent.path().join("xscreen Türkçe test.exe");
        fs::write(&target, b"old").unwrap();
        fs::write(stage.path().join(PAYLOAD), b"new").unwrap();
        (parent, stage, target)
    }

    #[test]
    fn portable_update_replaces_original_at_the_same_path() {
        let (_parent, stage, target) = fixture();
        assert!(is_stage_dir(stage.path()));
        replace_executable(stage.path(), &target, || Ok(())).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"new");
        assert_eq!(fs::read(stage.path().join(BACKUP)).unwrap(), b"old");
    }

    #[test]
    fn failed_launch_rolls_back_and_missing_payload_does_not_replace() {
        let (_parent, stage, target) = fixture();
        let failure = replace_executable(stage.path(), &target, || Err(io::Error::other("launch")))
            .unwrap_err();
        assert!(failure.backup.is_none());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(replace_executable(stage.path(), &target, || panic!("must not launch")).is_err());
        assert_eq!(fs::read(target).unwrap(), b"old");
    }

    #[test]
    fn helper_paths_are_limited_to_one_filename() {
        assert!(single_name(OsStr::new("Türkçe test.exe")));
        for path in [
            r"C:\xscreen.exe",
            r"C:xscreen.exe",
            r"..\xscreen.exe",
            "xscreen.exe:stream",
            ".",
            "xscreen.exe/",
        ] {
            assert!(!single_name(OsStr::new(path)), "{path:?}");
        }
    }

    #[test]
    fn launch_mode_distinguishes_manual_autostart_updated_and_rollback() {
        let valid_stage = format!("{STAGE_PREFIX}AbCdEf012345");
        assert_eq!(launch_mode_from_args::<[&str; 0], _>([]), LaunchMode::Manual);
        assert_eq!(
            launch_mode_from_args([crate::startup::AUTOSTART_ARG]),
            LaunchMode::Autostart
        );
        assert_eq!(
            launch_mode_from_args([CLEANUP, valid_stage.as_str()]),
            LaunchMode::Updated
        );
        assert_eq!(
            launch_mode_from_args([CLEANUP, valid_stage.as_str(), ROLLBACK]),
            LaunchMode::UpdateRollback
        );
        assert_eq!(
            launch_mode_from_args([ROLLBACK]),
            LaunchMode::UpdateRollback
        );
        assert_eq!(
            launch_mode_from_args([CLEANUP, "not-a-valid-stage"]),
            LaunchMode::Manual
        );
    }

    #[test]
    fn detect_install_kind_distinguishes_portable_user_and_all_users_installs() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("xscreen.exe");
        fs::write(&exe, b"bin").unwrap();

        let dir_with_slash = format!("{}\\", dir.path().display());

        // Without unins000.exe, always portable even if registry points here.
        assert_eq!(
            detect_install_kind(&exe, |_| Some(dir_with_slash.clone())),
            InstallKind::Portable
        );

        fs::write(dir.path().join(UNINSTALLER), b"unins").unwrap();
        let canonical_exe = fs::canonicalize(&exe).unwrap();

        // Matches HKCU install location (even with \\?\ verbatim prefix and trailing backslash).
        assert_eq!(
            detect_install_kind(&canonical_exe, |scope| match scope {
                InstallScope::CurrentUser => Some(dir_with_slash.clone()),
                InstallScope::AllUsers => None,
            }),
            InstallKind::Setup {
                scope: InstallScope::CurrentUser,
                dir: strip_verbatim_prefix(canonical_exe.parent().unwrap()),
            }
        );

        // Matches HKLM install location.
        assert_eq!(
            detect_install_kind(&canonical_exe, |scope| match scope {
                InstallScope::CurrentUser => None,
                InstallScope::AllUsers => Some(dir_with_slash.to_uppercase()),
            }),
            InstallKind::Setup {
                scope: InstallScope::AllUsers,
                dir: strip_verbatim_prefix(canonical_exe.parent().unwrap()),
            }
        );

        // Unrelated registry path -> portable.
        assert_eq!(
            detect_install_kind(&canonical_exe, |_| Some(r"C:\Other\xscreen\".into())),
            InstallKind::Portable
        );
    }

    #[test]
    fn setup_update_args_preserve_scope_dir_language_and_stage() {
        let stage = OsStr::new(".xscreen-update-AbCdEf012345");
        let args = setup_update_args(
            InstallScope::AllUsers,
            Path::new(r"\\?\C:\Program Files\xscreen"),
            Lang::Tr,
            stage,
        );
        let strings: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(strings.contains(&"/SP-".to_owned()));
        assert!(strings.contains(&"/SILENT".to_owned()));
        assert!(strings.contains(&"/CLOSEAPPLICATIONS".to_owned()));
        assert!(strings.contains(&"/ALLUSERS".to_owned()));
        assert!(strings.contains(&"/LANG=turkish".to_owned()));
        assert!(strings.contains(&r"/DIR=C:\Program Files\xscreen".to_owned()));
        assert!(strings.contains(&"/XSCREEN_STAGE=.xscreen-update-AbCdEf012345".to_owned()));

        let user_args = setup_update_args(
            InstallScope::CurrentUser,
            Path::new(r"C:\Users\ENES\AppData\Local\Programs\xscreen"),
            Lang::En,
            stage,
        );
        let user_strings: Vec<String> = user_args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(user_strings.contains(&"/CURRENTUSER".to_owned()));
        assert!(user_strings.contains(&"/LANG=english".to_owned()));
    }
}
