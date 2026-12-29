use std::collections::HashMap;

use serde::Serialize;
use winreg::enums::*;
use winreg::RegKey;

use crate::model::AppEntry;

const USERASSIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
/// Diferencia entre el tiempo de Windows (1601) y Unix (1970), en milisegundos.
const FILETIME_UNIX_DIFF_MS: i64 = 11_644_473_600_000;

#[derive(Debug, Clone, Serialize)]
pub struct LastUsed {
    pub id: String,
    pub last_used_ms: u64,
    /// Ejecutable asociado, solo para mostrar.
    pub exe: String,
}

/// ROT13: Windows guarda los nombres de UserAssist ofuscados con este cifrado.
fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
            _ => c,
        })
        .collect()
}

struct UsageEntry {
    exe_lower: String,
    exe_name: String,
    ts_ms: i64,
}

/// Lee el registro UserAssist del usuario actual: ejecutables usados y su ultima ejecucion.
fn read_user_assist() -> Vec<UsageEntry> {
    let mut out = Vec::new();
    let Ok(base) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(USERASSIST, KEY_READ) else {
        return out;
    };
    for guid in base.enum_keys().flatten() {
        let Ok(guid_key) = base.open_subkey_with_flags(&guid, KEY_READ) else {
            continue;
        };
        let Ok(count_key) = guid_key.open_subkey_with_flags("Count", KEY_READ) else {
            continue;
        };
        for name in count_key.enum_values().flatten().map(|(n, _)| n) {
            let Ok(raw) = count_key.get_raw_value(&name) else {
                continue;
            };
            let bytes = &raw.bytes;
            // Formato moderno (Windows 7+): 72 bytes, ultima ejecucion en el byte 60.
            if bytes.len() < 68 {
                continue;
            }
            let ft = u64::from_le_bytes([
                bytes[60], bytes[61], bytes[62], bytes[63], bytes[64], bytes[65], bytes[66], bytes[67],
            ]);
            if ft == 0 {
                continue;
            }
            let ts_ms = (ft / 10_000) as i64 - FILETIME_UNIX_DIFF_MS;
            if ts_ms <= 0 {
                continue;
            }
            let decoded = rot13(&name);
            let exe = decoded.rsplit('\\').next().unwrap_or(&decoded).trim().to_string();
            if !exe.to_lowercase().ends_with(".exe") {
                continue;
            }
            let exe_lower = decoded.to_lowercase();
            out.push(UsageEntry { exe_lower, exe_name: exe, ts_ms });
        }
    }
    out
}

fn base_norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Cruza las apps instaladas con UserAssist y devuelve la fecha de ultimo uso cuando se puede deducir.
pub fn match_last_used(entries: &[AppEntry]) -> Vec<LastUsed> {
    let usage = read_user_assist();
    if usage.is_empty() {
        return Vec::new();
    }

    let mut by_path: HashMap<String, usize> = HashMap::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, u) in usage.iter().enumerate() {
        by_path
            .entry(u.exe_lower.clone())
            .and_modify(|idx| {
                if usage[*idx].ts_ms < u.ts_ms {
                    *idx = i;
                }
            })
            .or_insert(i);
        let name = u.exe_name.to_lowercase();
        by_name
            .entry(name)
            .and_modify(|idx| {
                if usage[*idx].ts_ms < u.ts_ms {
                    *idx = i;
                }
            })
            .or_insert(i);
    }

    let mut result = Vec::new();
    for e in entries {
        let mut best_ts: i64 = i64::MIN;
        let mut best_exe: Option<String> = None;

        // 1. Por la ruta del ejecutable del icono.
        let mut icon_dir: Option<String> = None;
        if let Some(icon) = e.display_icon.as_deref() {
            let raw = icon.trim().trim_matches('"');
            let raw = raw.rsplit_once(',').map(|(a, _)| a).unwrap_or(raw);
            let low = raw.to_lowercase();
            if low.ends_with(".exe") {
                if let Some(&i) = by_path.get(&low) {
                    let u = &usage[i];
                    if u.ts_ms > best_ts {
                        best_ts = u.ts_ms;
                        best_exe = Some(u.exe_name.clone());
                    }
                }
                if let Some((dir, _)) = low.rsplit_once('\\') {
                    icon_dir = Some(format!("{}\\", dir));
                }
            }
        }

        // 2. Por cualquier ejecutable dentro de la carpeta de instalacion.
        let dir_prefix = e
            .install_location
            .as_deref()
            .map(|s| s.trim().trim_matches('"').replace('/', "\\").to_lowercase())
            .filter(|s| !s.is_empty())
            .map(|s| if s.ends_with('\\') { s } else { format!("{}\\", s) })
            .or(icon_dir);
        if let Some(prefix) = dir_prefix {
            for u in &usage {
                if u.exe_lower.starts_with(&prefix) && u.ts_ms > best_ts {
                    best_ts = u.ts_ms;
                    best_exe = Some(u.exe_name.clone());
                }
            }
        }

        // 3. Por nombre: el ejecutable coincide con el nombre de la app.
        if best_exe.is_none() {
            let app_norm = base_norm(&e.name);
            if app_norm.len() >= 4 {
                for (name, &i) in &by_name {
                    let stem = name.trim_end_matches(".exe");
                    let stem_norm = base_norm(stem);
                    if stem_norm.len() >= 4
                        && (stem_norm == app_norm
                            || (stem_norm.len() >= 5 && app_norm.starts_with(&stem_norm)))
                    {
                        let u = &usage[i];
                        if u.ts_ms > best_ts {
                            best_ts = u.ts_ms;
                            best_exe = Some(u.exe_name.clone());
                        }
                    }
                }
            }
        }

        if let Some(exe) = best_exe {
            result.push(LastUsed {
                id: e.id.clone(),
                last_used_ms: best_ts.max(0) as u64,
                exe,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot13_roundtrip() {
        assert_eq!(
            rot13(&rot13(r"C:\Program Files\App\app.exe")),
            r"C:\Program Files\App\app.exe"
        );
        assert_eq!(rot13(r"P:\Ncc\Ncc.rkr").to_lowercase(), r"c:\app\app.exe");
    }
}
