use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cache;
use crate::model::AppEntry;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
const MAX_FILES: usize = 400_000;
/// Un tamano medido se vuelve a calcular despues de 7 dias.
pub const SIZE_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SizeCacheEntry {
    /// None = la app no tiene una carpeta medible.
    pub bytes: Option<u64>,
    pub checked_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SizeEntry {
    pub id: String,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Leftover {
    pub path: String,
    pub bytes: u64,
    /// "carpeta" | "archivo" | "acceso directo"
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CleanResult {
    pub removed: Vec<String>,
    pub failed: Vec<String>,
    pub freed_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct SizesFile {
    schema: u32,
    entries: HashMap<String, SizeCacheEntry>,
}

fn sizes_path() -> PathBuf {
    cache::data_dir().join("cache").join("sizes.json")
}

/// Lee los tamanos medidos que quedaron guardados en disco.
pub fn read_sizes_cache() -> HashMap<String, SizeCacheEntry> {
    let Ok(raw) = fs::read(sizes_path()) else {
        return HashMap::new();
    };
    let Ok(file) = serde_json::from_slice::<SizesFile>(&raw) else {
        return HashMap::new();
    };
    if file.schema != 1 {
        return HashMap::new();
    }
    file.entries
}

/// Guarda los tamanos medidos de forma atomica (temporal + renombre).
pub fn write_sizes_cache(entries: &HashMap<String, SizeCacheEntry>) -> std::io::Result<()> {
    let file = SizesFile {
        schema: 1,
        entries: entries.clone(),
    };
    let path = sizes_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec(&file).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    fs::write(&tmp, data)?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
}

fn env_dir(var: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(var)?);
    if p.is_dir() {
        Some(p)
    } else {
        None
    }
}

fn program_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(p) = env_dir(var) {
            if !out.iter().any(|q: &PathBuf| q == &p) {
                out.push(p);
            }
        }
    }
    out
}

/// Carpetas del sistema donde se buscan restos. Nunca se toca nada fuera de aqui.
fn root_list() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    roots.extend(program_files());
    if let Some(p) = env_dir("ProgramData") {
        roots.push(p);
    }
    if let Some(local) = env_dir("LOCALAPPDATA") {
        if let Some(parent) = local.parent() {
            let low = parent.join("LocalLow");
            if low.is_dir() {
                roots.push(low);
            }
        }
        roots.push(local);
    }
    if let Some(p) = env_dir("APPDATA") {
        let menu = p.join(r"Microsoft\Windows\Start Menu\Programs");
        if menu.is_dir() {
            roots.push(menu);
        }
        let desktop = p.join("Desktop");
        if desktop.is_dir() {
            roots.push(desktop);
        }
        roots.push(p);
    }
    if let Some(p) = env_dir("PUBLIC") {
        let menu = p.join(r"Microsoft\Windows\Start Menu\Programs");
        if menu.is_dir() {
            roots.push(menu);
        }
        let desktop = p.join("Desktop");
        if desktop.is_dir() {
            roots.push(desktop);
        }
    }
    roots
}

fn lower_str(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn is_inside(root: &Path, path: &Path) -> bool {
    let r = lower_str(root);
    let p = lower_str(path);
    p.len() > r.len() && p.starts_with(&r) && p.as_bytes()[r.len()] == b'\\'
}

/// Carpetas que no se miden ni se marcan como restos: son del sistema o son la raiz de todo.
fn is_protected_dir(dir: &Path) -> bool {
    let low = lower_str(dir);
    let trimmed = low.trim_end_matches('\\');
    if trimmed.len() <= 3 && trimmed.ends_with(':') {
        return true; // C:\
    }
    for root in root_list() {
        if lower_str(&root).trim_end_matches('\\') == trimmed {
            return true;
        }
    }
    if let Some(w) = env_dir("WINDIR") {
        let w = lower_str(&w);
        if low.starts_with(&w) {
            return true;
        }
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        name.as_str(),
        "windows" | "system32" | "syswow64" | "winsxs" | "users" | "local" | "roaming" | "temp" | "common files"
    )
}

/// Carpeta de instalacion real de la app, si se puede deducir y es segura de medir.
pub fn install_dir(entry: &AppEntry) -> Option<PathBuf> {
    if let Some(loc) = entry.install_location.as_deref() {
        let loc = loc.trim().trim_matches('"');
        if !loc.is_empty() {
            let p = PathBuf::from(loc);
            if p.is_dir() && !is_protected_dir(&p) {
                return Some(p);
            }
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(icon) = entry.display_icon.as_deref() {
        let raw = icon.trim().trim_matches('"');
        // DisplayIcon puede terminar en ",0" (indice del icono).
        let raw = raw.rsplit_once(',').map(|(a, _)| a).unwrap_or(raw);
        if !raw.is_empty() {
            let p = PathBuf::from(raw);
            if let Some(parent) = p.parent() {
                if parent.is_dir() {
                    candidates.push(parent.to_path_buf());
                }
            }
        }
    }
    if let Some(un) = entry.uninstall_string.as_deref() {
        if let Some(exe) = exe_of(un) {
            if let Some(parent) = Path::new(&exe).parent() {
                if parent.is_dir() {
                    candidates.push(parent.to_path_buf());
                }
            }
        }
    }
    for dir in candidates {
        if !is_protected_dir(&dir) {
            return Some(dir);
        }
    }
    None
}

/// Ruta del ejecutable del desinstalador declarado, si existe en disco.
pub fn uninstaller_path(entry: &AppEntry) -> Option<PathBuf> {
    let raw = entry.uninstall_string.as_deref()?;
    let exe = exe_of(raw)?;
    let p = PathBuf::from(exe);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

/// Extrae la ruta del ejecutable de una linea de comando simple.
fn exe_of(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        let p = &rest[..end];
        return if p.len() > 3 { Some(p.to_string()) } else { None };
    }
    let lower = s.to_lowercase();
    if let Some(idx) = lower.find(".exe") {
        return Some(s[..idx + 4].to_string());
    }
    None
}

/// Suma el tamano de una carpeta caminando sus archivos. No sigue enlaces ni puntos de reanalisis.
pub fn dir_size(dir: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(dir).ok()?;
    if meta.file_type().is_file() {
        return Some(meta.len());
    }
    if !meta.is_dir() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
    }

    let mut total: u64 = 0;
    let mut seen: usize = 0;
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(rd) = fs::read_dir(&current) else {
            continue;
        };
        for entry in rd.flatten() {
            seen += 1;
            if seen > MAX_FILES {
                return Some(total);
            }
            let Ok(m) = entry.metadata() else {
                continue;
            };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    continue;
                }
            }
            let ft = m.file_type();
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total = total.saturating_add(m.len());
            }
        }
    }
    Some(total)
}

/// Deja solo letras y numeros en minuscula.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Una ficha que es solo una version: "23.01", "v2.0", "2021". No incluye "7-Zip".
fn is_version_token(t: &str) -> bool {
    let low = t.to_lowercase();
    let body = low.strip_prefix('v').unwrap_or(&low);
    let mut chars = body.chars();
    match chars.next() {
        Some(c) if c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_digit() || c == '.' || c == '_' || c == '-')
}

/// Nombre base sin sufijos de version ni arquitectura ("7-Zip 23.01 (x64)" -> "7zip").
fn base_name(name: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for token in name.split_whitespace() {
        let low = token.to_lowercase();
        let is_arch = matches!(low.as_str(), "(x64)" | "(x86)" | "x64" | "x86" | "x86_64" | "x32" | "32-bit" | "64-bit");
        if is_arch || is_version_token(&low) {
            break;
        }
        parts.push(token);
    }
    if parts.is_empty() {
        name.to_string()
    } else {
        name[..parts.join(" ").len()].to_string()
    }
}

fn name_matches(folder_norm: &str, full: &str, base: &str) -> bool {
    if folder_norm.is_empty() {
        return false;
    }
    if folder_norm == full || folder_norm == base {
        return true;
    }
    base.len() >= 4 && folder_norm.starts_with(base)
}

/// Busca carpetas, archivos y accesos directos que quedaron de la app.
pub fn find_leftovers(entry_name: &str, install_location: Option<&str>) -> Vec<Leftover> {
    let full = norm(entry_name);
    let base = norm(&base_name(entry_name));
    if base.len() < 3 {
        return Vec::new();
    }
    let roots = root_list();
    let mut found: Vec<Leftover> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    let push = |path: PathBuf, kind: &str, found: &mut Vec<Leftover>, seen: &mut Vec<String>| {
        let key = lower_str(&path);
        if seen.contains(&key) {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return;
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return;
            }
        }
        // Nunca se marca una raiz completa como resto.
        if roots.iter().any(|r| lower_str(r) == key || !is_inside(r, &path)) {
            return;
        }
        let bytes = if meta.is_dir() {
            dir_size(&path).unwrap_or(0)
        } else {
            meta.len()
        };
        seen.push(key);
        found.push(Leftover {
            path: path.to_string_lossy().to_string(),
            bytes,
            kind: kind.to_string(),
        });
    };

    // 1. La carpeta declarada como ubicacion de instalacion, si sigue existiendo.
    if let Some(loc) = install_location {
        let loc = loc.trim().trim_matches('"');
        if !loc.is_empty() {
            let p = PathBuf::from(loc);
            if p.is_dir() {
                push(p, "carpeta", &mut found, &mut seen);
            }
        }
    }

    // 2. Coincidencias por nombre en las carpetas del sistema.
    for root in &roots {
        let Ok(rd) = fs::read_dir(root) else {
            continue;
        };
        let is_menu = lower_str(root).contains("start menu") || lower_str(root).ends_with("\\desktop");
        for e in rd.flatten() {
            let path = e.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let fname = match path.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => continue,
            };
            if meta.is_dir() {
                let n = norm(&fname);
                if name_matches(&n, &full, &base) {
                    push(path, "carpeta", &mut found, &mut seen);
                }
            } else if is_menu && fname.to_lowercase().ends_with(".lnk") {
                let stem = &fname[..fname.len() - 4];
                let n = norm(stem);
                if name_matches(&n, &full, &base) {
                    push(path, "acceso directo", &mut found, &mut seen);
                }
            }
        }
    }

    found.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    found.truncate(40);
    found
}

/// Mueve a la papelera las rutas indicadas. Solo acepta rutas dentro de las carpetas permitidas.
pub fn clean_leftovers(paths: &[String]) -> CleanResult {
    let roots = root_list();
    let mut out = CleanResult {
        removed: Vec::new(),
        failed: Vec::new(),
        freed_bytes: 0,
    };

    for raw in paths {
        let path = PathBuf::from(raw);
        let key = lower_str(&path);
        let allowed = roots.iter().any(|r| is_inside(r, &path));
        if !allowed || !path.exists() {
            out.failed.push(raw.clone());
            continue;
        }
        let meta = fs::symlink_metadata(&path).ok();
        #[cfg(windows)]
        let is_link = {
            use std::os::windows::fs::MetadataExt;
            meta.as_ref()
                .map(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
                .unwrap_or(false)
        };
        #[cfg(not(windows))]
        let is_link = false;
        if is_link {
            out.failed.push(raw.clone());
            continue;
        }
        let bytes = meta
            .as_ref()
            .map(|m| {
                if m.is_dir() {
                    dir_size(&path).unwrap_or(0)
                } else {
                    m.len()
                }
            })
            .unwrap_or(0);

        if recycle(&path) {
            let _ = key;
            out.freed_bytes = out.freed_bytes.saturating_add(bytes);
            out.removed.push(raw.clone());
        } else {
            out.failed.push(raw.clone());
        }
    }
    out
}

/// Envia una ruta a la papelera con la API de shell (se puede recuperar).
fn recycle(path: &Path) -> bool {
    use winapi::um::shellapi::{
        SHFileOperationW, SHFILEOPSTRUCTW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
        FOF_NOERRORUI, FOF_SILENT,
    };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain([0u16, 0u16])
        .collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.hwnd = std::ptr::null_mut();
    op.wFunc = FO_DELETE as u32;
    op.pFrom = wide.as_ptr();
    op.pTo = std::ptr::null();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    op.fAnyOperationsAborted = 0;
    op.hNameMappings = std::ptr::null_mut();
    op.lpszProgressTitle = std::ptr::null();
    let rc = unsafe { SHFileOperationW(&mut op) };
    rc == 0 && op.fAnyOperationsAborted == 0
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_name_strips_version_and_arch() {
        assert_eq!(base_name("7-Zip 23.01 (x64)"), "7-Zip");
        assert_eq!(base_name("My App v2.0"), "My App");
        assert_eq!(base_name("Solo"), "Solo");
    }

    #[test]
    fn name_matches_works() {
        let full = norm("7-Zip 23.01 (x64)");
        let base = norm(&base_name("7-Zip 23.01 (x64)"));
        assert!(name_matches(&norm("7-Zip"), &full, &base));
        assert!(name_matches(&norm("7-Zip 23.01"), &full, &base));
        assert!(!name_matches(&norm("WinRAR"), &full, &base));
    }

    #[test]
    fn protected_dirs_are_rejected() {
        assert!(is_protected_dir(Path::new(r"C:\")));
        assert!(is_protected_dir(Path::new(r"C:\Windows\System32")));
    }
}
