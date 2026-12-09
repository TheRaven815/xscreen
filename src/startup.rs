//! HKCU Run. HKLM yok, yönetici yok.

use std::path::Path;

const NAME: &str = "xscreen";
pub const AUTOSTART_ARG: &str = "--autostart";

fn command_line(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

fn needs_autostart_migration(existing: &str, exe: &Path) -> bool {
    let trimmed = existing.trim().trim_matches('"');
    trimmed.eq_ignore_ascii_case(&exe.to_string_lossy())
}

pub fn set(enabled: bool) -> std::io::Result<()> {
    unsafe {
        use windows::{
            Win32::{
                Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
                System::Registry::{
                    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
                    RegOpenKeyExW, RegSetValueExW,
                },
            },
            core::{PCWSTR, w},
        };
        let mut key = Default::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            KEY_SET_VALUE,
            &mut key,
        )
        .ok()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        let name: Vec<u16> = NAME.encode_utf16().chain(Some(0)).collect();
        let result = if enabled {
            let exe = std::env::current_exe()?;
            let cmd = command_line(&exe);
            let wide: Vec<u16> = cmd.encode_utf16().chain(Some(0)).collect();
            RegSetValueExW(
                key,
                PCWSTR(name.as_ptr()),
                None,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    wide.as_ptr().cast(),
                    wide.len() * 2,
                )),
            )
        } else {
            RegDeleteValueW(key, PCWSTR(name.as_ptr()))
        };
        let _ = RegCloseKey(key);
        if result == ERROR_SUCCESS || (!enabled && result == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(std::io::Error::other(result.to_hresult().message()))
        }
    }
}

fn current_value() -> Option<String> {
    unsafe {
        use windows::{
            Win32::System::Registry::{
                HKEY_CURRENT_USER, KEY_QUERY_VALUE, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW,
                RegOpenKeyExW,
            },
            core::w,
        };
        let mut key = Default::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return None;
        }
        let name: Vec<u16> = NAME.encode_utf16().chain(Some(0)).collect();
        let mut kind = Default::default();
        let mut bytes = 0u32;
        let query_len = RegGetValueW(
            key,
            None,
            windows::core::PCWSTR(name.as_ptr()),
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
                windows::core::PCWSTR(name.as_ptr()),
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

/// Upgrade legacy HKCU Run entries (written without `--autostart`) for this executable in place.
pub fn sync_if_set() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Some(existing) = current_value()
        && needs_autostart_migration(&existing, &exe)
    {
        let _ = set(true);
    }
}

pub fn is_set() -> bool {
    current_value().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_line_quotes_path_and_adds_flag() {
        let exe = Path::new(r"C:\Program Files\xscreen\xscreen.exe");
        assert_eq!(
            command_line(exe),
            r#""C:\Program Files\xscreen\xscreen.exe" --autostart"#
        );
    }

    #[test]
    fn legacy_autostart_migration_only_matches_same_exe_without_flag() {
        let exe = Path::new(r"C:\Tools\xscreen.exe");
        assert!(needs_autostart_migration(r"C:\Tools\xscreen.exe", exe));
        assert!(needs_autostart_migration(r#""c:\tools\xscreen.exe""#, exe));
        assert!(!needs_autostart_migration(
            r#""C:\Tools\xscreen.exe" --autostart"#,
            exe
        ));
        assert!(!needs_autostart_migration(r"D:\Other\xscreen.exe", exe));
    }
}
