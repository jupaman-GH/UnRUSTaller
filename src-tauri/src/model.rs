use serde::{Deserialize, Serialize};

/// Una aplicacion instalada, leida de las claves de desinstalacion del registro.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppEntry {
    /// Identificador estable: hive + vista + subclave del registro.
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    /// Fecha en formato YYYY-MM-DD.
    pub install_date: Option<String>,
    /// Tamano declarado por la app, en KB.
    pub estimated_size_kb: Option<u64>,
    pub display_icon: Option<String>,
    pub url: Option<String>,
    /// "msi" si usa Windows Installer, "exe" en otro caso.
    pub kind: String,
    /// 64 o 32, segun la vista del registro.
    pub registry_view: u8,
    /// "HKLM" o "HKCU".
    pub hive: String,
    pub windows_installer: bool,
    /// La app pide no poder quitarse desde el panel de control.
    pub no_remove: bool,
    pub removable: bool,
}

impl AppEntry {
    pub fn search_key(&self) -> (String, String, String) {
        (
            self.name.to_lowercase(),
            self.version.clone().unwrap_or_default().to_lowercase(),
            self.publisher.clone().unwrap_or_default().to_lowercase(),
        )
    }
}

/// Resultado de un escaneo del registro.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub entries: Vec<AppEntry>,
    /// Tiempo total del escaneo en milisegundos.
    pub scan_ms: f64,
    /// Milisegundos que tardo la lectura de cada raiz del registro.
    pub roots_ms: Vec<RootTiming>,
    pub saved_to_cache: bool,
    pub cache_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RootTiming {
    pub label: String,
    pub ms: f64,
    pub keys: usize,
}

/// Contenido del archivo de cache en disco.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheFile {
    pub schema: u32,
    /// Momento en que se guardo la cache (milisegundos desde Unix).
    pub saved_at_unix_ms: u64,
    pub scan_ms: f64,
    pub entries: Vec<AppEntry>,
}
