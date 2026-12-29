use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use crate::disk::{self, SizeCacheEntry};
use crate::model::AppEntry;
use crate::uninstall::UninstallJob;

/// Datos compartidos entre comandos: apps conocidas, iconos ya extraidos,
/// efecto de fondo activo, trabajos de desinstalacion, tamanos reales y ultimo uso.
pub struct AppState {
    pub entries: Mutex<HashMap<String, AppEntry>>,
    pub icons: Mutex<HashMap<String, Option<String>>>,
    pub jobs: Mutex<HashMap<String, UninstallJob>>,
    /// Trabajos para los que se pidio cancelar la desinstalacion en curso.
    pub cancels: Mutex<HashSet<String>>,
    pub mica: AtomicBool,
    pub acrylic: AtomicBool,
    /// Tamanos medidos en disco, persistidos en cache/sizes.json.
    pub sizes: Mutex<HashMap<String, SizeCacheEntry>>,
    /// Fecha de ultimo uso por app, en milisegundos Unix.
    pub last_used: Mutex<HashMap<String, u64>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            icons: Mutex::new(HashMap::new()),
            jobs: Mutex::new(HashMap::new()),
            cancels: Mutex::new(HashSet::new()),
            mica: AtomicBool::new(false),
            acrylic: AtomicBool::new(false),
            sizes: Mutex::new(disk::read_sizes_cache()),
            last_used: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_entries(&self, entries: &[AppEntry]) {
        let mut map = self.entries.lock().unwrap();
        map.clear();
        for e in entries {
            map.insert(e.id.clone(), e.clone());
        }
    }

    pub fn update_entries(&self, entries: &[AppEntry]) {
        self.set_entries(entries);
        // Si una app cambio, su icono puede cambiar: se invalida la cache de iconos.
        self.icons.lock().unwrap().clear();
    }
}
