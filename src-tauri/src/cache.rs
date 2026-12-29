use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::model::{AppEntry, CacheFile};

pub const SCHEMA: u32 = 1;

/// Carpeta de datos de la app: %LOCALAPPDATA%\UninRustable.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("UninRustable")
}

pub fn cache_path() -> PathBuf {
    data_dir().join("cache").join("apps.json")
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lee la cache del disco. Devuelve None si no existe o si es de otra version.
pub fn read() -> Option<CacheFile> {
    let raw = fs::read(cache_path()).ok()?;
    let file: CacheFile = serde_json::from_slice(&raw).ok()?;
    if file.schema != SCHEMA {
        return None;
    }
    Some(file)
}

/// Igual que read(), pero informa cuanto tardo la lectura.
pub fn read_timed() -> (Option<CacheFile>, f64) {
    let started = Instant::now();
    let file = read();
    (file, started.elapsed().as_secs_f64() * 1000.0)
}

/// Escribe la cache de forma atomica: primero a un archivo temporal, luego lo renombra.
pub fn write(entries: &[AppEntry], scan_ms: f64) -> io::Result<CacheFile> {
    let file = CacheFile {
        schema: SCHEMA,
        saved_at_unix_ms: now_unix_ms(),
        scan_ms,
        entries: entries.to_vec(),
    };
    let path = cache_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec(&file).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(&tmp, data)?;
    if path.exists() {
        // En Windows rename no reemplaza un archivo existente.
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)?;
    Ok(file)
}
