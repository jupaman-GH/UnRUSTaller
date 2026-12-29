use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cache;

const MAX_ENTRIES: usize = 300;

/// Un intento de desinstalacion guardado en el historial.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    #[serde(default)]
    pub publisher: Option<String>,
    /// "success" | "failed" | "cancelled" | "incomplete"
    pub status: String,
    pub message: String,
    pub exit_code: Option<i32>,
    pub silent: bool,
    pub elevated: bool,
    #[serde(default)]
    pub restore_point: bool,
    #[serde(default)]
    pub restore_note: Option<String>,
    #[serde(default)]
    pub leftovers_bytes: u64,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
    pub elapsed_ms: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct HistoryFile {
    schema: u32,
    entries: Vec<HistoryEntry>,
}

fn history_path() -> PathBuf {
    cache::data_dir().join("history.json")
}

/// Lee el historial completo, del mas nuevo al mas viejo.
pub fn read() -> Vec<HistoryEntry> {
    let Ok(raw) = fs::read(history_path()) else {
        return Vec::new();
    };
    let Ok(file) = serde_json::from_slice::<HistoryFile>(&raw) else {
        return Vec::new();
    };
    if file.schema != 1 {
        return Vec::new();
    }
    file.entries
}

fn write(entries: &[HistoryEntry]) -> io::Result<()> {
    let file = HistoryFile {
        schema: 1,
        entries: entries.to_vec(),
    };
    let path = history_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec(&file).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(&tmp, data)?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
}

/// Agrega una entrada al principio del historial y recorta el total.
pub fn add(entry: HistoryEntry) -> io::Result<()> {
    let mut entries = read();
    entries.insert(0, entry);
    entries.truncate(MAX_ENTRIES);
    write(&entries)
}

pub fn clear() -> io::Result<()> {
    let path = history_path();
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}
