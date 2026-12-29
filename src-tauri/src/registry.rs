use std::collections::HashSet;
use std::time::Instant;

use winreg::enums::*;
use winreg::{RegKey, HKEY};

use crate::model::{AppEntry, RootTiming};

const UNINSTALL_SUBKEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_SUBKEY_HKCU: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

struct Root {
    label: &'static str,
    hive: &'static str,
    root: HKEY,
    view_flag: u32,
    view: u8,
    subkey: &'static str,
}

/// Lee todas las claves de desinstalacion de HKLM (64 y 32 bits) y HKCU.
/// Devuelve la lista ordenada, ya filtrada y sin duplicados.
pub fn scan() -> Vec<AppEntry> {
    scan_with_timings().0
}

pub fn scan_labelled() -> (Vec<AppEntry>, Vec<RootTiming>) {
    scan_with_timings()
}

fn scan_with_timings() -> (Vec<AppEntry>, Vec<RootTiming>) {
    let roots = [
        Root {
            label: "HKLM 64 bits",
            hive: "HKLM",
            root: HKEY_LOCAL_MACHINE,
            view_flag: KEY_WOW64_64KEY,
            view: 64,
            subkey: UNINSTALL_SUBKEY,
        },
        Root {
            label: "HKLM 32 bits",
            hive: "HKLM",
            root: HKEY_LOCAL_MACHINE,
            view_flag: KEY_WOW64_32KEY,
            view: 32,
            subkey: UNINSTALL_SUBKEY,
        },
        Root {
            label: "HKCU 64 bits",
            hive: "HKCU",
            root: HKEY_CURRENT_USER,
            view_flag: KEY_WOW64_64KEY,
            view: 64,
            subkey: UNINSTALL_SUBKEY_HKCU,
        },
    ];

    let mut entries = Vec::with_capacity(256);
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut timings = Vec::with_capacity(roots.len());

    for r in &roots {
        let started = Instant::now();
        let mut keys = 0usize;

        if let Ok(base) = RegKey::predef(r.root).open_subkey_with_flags(r.subkey, KEY_READ | r.view_flag)
        {
            for name in base.enum_keys().flatten() {
                keys += 1;
                let Ok(key) = base.open_subkey_with_flags(&name, KEY_READ | r.view_flag) else {
                    continue;
                };
                if let Some(entry) = read_entry(&key, r, &name) {
                    if seen.insert(entry.search_key()) {
                        entries.push(entry);
                    }
                }
            }
        }

        timings.push(RootTiming {
            label: r.label.to_string(),
            ms: elapsed_ms(started),
            keys,
        });
    }

    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.version.cmp(&b.version))
    });

    (entries, timings)
}

fn read_entry(key: &RegKey, root: &Root, subkey_name: &str) -> Option<AppEntry> {
    // DisplayName es el primer filtro: si no existe, la clave no es una app.
    let name = read_string(key, "DisplayName")?;

    // Actualizaciones, componentes del sistema y parches no son apps instaladas.
    if read_dword(key, "SystemComponent") == Some(1) {
        return None;
    }
    if read_string(key, "ParentKeyName").is_some() {
        return None;
    }
    if let Some(release) = read_string(key, "ReleaseType") {
        let release = release.to_lowercase();
        if release.contains("update") || release.contains("hotfix") || release.contains("security") {
            return None;
        }
    }

    let windows_installer = read_dword(key, "WindowsInstaller") == Some(1);
    let uninstall_string = read_string(key, "UninstallString");
    let no_remove = read_dword(key, "NoRemove") == Some(1);

    let kind = if windows_installer
        || uninstall_string
            .as_deref()
            .map(|s| s.to_lowercase().contains("msiexec"))
            .unwrap_or(false)
    {
        "msi"
    } else {
        "exe"
    };

    let removable = !no_remove && uninstall_string.is_some();

    Some(AppEntry {
        id: format!("{}\\{}\\{}", root.hive, root.view, subkey_name),
        name,
        version: read_string(key, "DisplayVersion"),
        publisher: read_string(key, "Publisher"),
        install_location: read_string(key, "InstallLocation"),
        uninstall_string,
        quiet_uninstall_string: read_string(key, "QuietUninstallString"),
        install_date: read_string(key, "InstallDate")
            .as_deref()
            .and_then(parse_install_date),
        estimated_size_kb: read_dword(key, "EstimatedSize").map(|v| v as u64),
        display_icon: read_string(key, "DisplayIcon"),
        url: read_string(key, "URLInfoAbout").or_else(|| read_string(key, "HelpLink")),
        kind: kind.to_string(),
        registry_view: root.view,
        hive: root.hive.to_string(),
        windows_installer,
        no_remove,
        removable,
    })
}

fn read_string(key: &RegKey, name: &str) -> Option<String> {
    let value: String = key.get_value(name).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn read_dword(key: &RegKey, name: &str) -> Option<u32> {
    if let Ok(v) = key.get_value::<u32, _>(name) {
        return Some(v);
    }
    // Algunas apps guardan el DWORD como texto.
    read_string(key, name)?.parse::<u32>().ok()
}

/// Convierte YYYYMMDD a YYYY-MM-DD. Devuelve None si la fecha no es valida.
pub fn parse_install_date(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 8 {
        return None;
    }
    let year = &digits[0..4];
    let month: u32 = digits[4..6].parse().ok()?;
    let day: u32 = digits[6..8].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{}-{}-{}", year, &digits[4..6], &digits[6..8]))
}

pub fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::parse_install_date;

    #[test]
    fn parses_valid_dates() {
        assert_eq!(parse_install_date("20240531").as_deref(), Some("2024-05-31"));
        assert_eq!(parse_install_date("2024-05-31").as_deref(), Some("2024-05-31"));
    }

    #[test]
    fn rejects_invalid_dates() {
        assert_eq!(parse_install_date(""), None);
        assert_eq!(parse_install_date("20241301"), None);
        assert_eq!(parse_install_date("20240010"), None);
        assert_eq!(parse_install_date("abc"), None);
    }
}
