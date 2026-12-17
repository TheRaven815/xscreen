use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[cfg(not(test))]
pub fn profile_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("xscreen"))
}

// UI tests exercise real persistence (including quit-time recovery cleanup).
// Never change process-wide APPDATA or fall back to the signed-in user's files.
#[cfg(test)]
pub fn profile_dir() -> Option<PathBuf> {
    thread_local! {
        static PROFILE: tempfile::TempDir = tempfile::tempdir().expect("create test profile");
    }
    Some(PROFILE.with(|dir| dir.path().to_owned()))
}

// Stage in the destination directory so publication never crosses volumes.
fn stage(dir: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    std::fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    stage(dir, bytes)?.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn new_png(dir: &Path, stamp: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    new_png_with_limit(dir, stamp, bytes, 1024)
}

fn new_png_with_limit(dir: &Path, stamp: &str, bytes: &[u8], attempts: u32) -> io::Result<PathBuf> {
    let mut file = stage(dir, bytes)?;
    for n in 1..=attempts {
        let path = if n == 1 {
            dir.join(format!("{stamp}.png"))
        } else {
            dir.join(format!("{stamp}_{n}.png"))
        };
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("No available PNG filename after {attempts} attempts"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausting_names_preserves_existing_files_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["shot.png", "shot_2.png"] {
            std::fs::write(dir.path().join(name), b"original").unwrap();
        }
        let err = new_png_with_limit(dir.path(), "shot", b"new", 2).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        for name in ["shot.png", "shot_2.png"] {
            assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), b"original");
        }
    }

    #[test]
    fn concurrent_saves_never_replace_an_existing_capture() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let original = folder.join("same.png");
        std::fs::write(&original, b"original").unwrap();
        std::thread::scope(|scope| {
            for i in 0..20u8 {
                scope.spawn(move || {
                    let pixels = [i, 20, 30, 255].repeat(16);
                    let png = crate::native::encode_png_for_disk(4, 4, &pixels).unwrap();
                    new_png(folder, "same", &png).unwrap();
                });
            }
        });
        assert_eq!(std::fs::read(original).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 21);
        let mut colors = (2..=21)
            .map(|n| {
                let path = folder.join(format!("same_{n}.png"));
                crate::album::decode_bgra(&path).unwrap().0[0]
            })
            .collect::<Vec<_>>();
        colors.sort_unstable();
        assert_eq!(colors, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn failed_replacement_leaves_old_data_and_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        replace(&path, b"old").unwrap();
        let mut permissions = path.metadata().unwrap().permissions();
        let original = permissions.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        let result = replace(&path, b"new");
        std::fs::set_permissions(&path, original).unwrap();
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        replace(&path, b"new").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"new");
    }
}
