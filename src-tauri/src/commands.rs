use std::sync::atomic::Ordering;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::cache;
use crate::disk::{self, CleanResult, SizeCacheEntry, SizeEntry};
use crate::history::{self, HistoryEntry};
use crate::icon;
use crate::model::{AppEntry, CacheFile, ScanResult};
use crate::registry;
use crate::state::AppState;
use crate::uninstall::{self, UninstallJob, UninstallPlan};
use crate::usage::{self, LastUsed};

/// Version de la app, tomada de Cargo.toml al compilar.
#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Devuelve la cache en disco sin tocar el registro. Respuesta casi instantanea.
#[tauri::command]
pub fn read_cache() -> Option<CacheFile> {
    cache::read()
}

/// Lee el registro de desinstalacion, guarda la cache y devuelve la lista con tiempos.
#[tauri::command]
pub fn scan_registry(state: State<'_, AppState>) -> ScanResult {
    let started = Instant::now();
    let (entries, roots_ms) = registry::scan_labelled();
    let scan_ms = registry::elapsed_ms(started);

    state.update_entries(&entries);

    let cache_started = Instant::now();
    let saved_to_cache = cache::write(&entries, scan_ms).is_ok();
    let cache_ms = registry::elapsed_ms(cache_started);

    ScanResult {
        entries,
        scan_ms,
        roots_ms,
        saved_to_cache,
        cache_ms,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct IconResult {
    pub id: String,
    pub data_url: Option<String>,
}

/// Devuelve los iconos de las apps pedidas. Las extrae en un hilo aparte para
/// no bloquear la interfaz, y las guarda en memoria para no repetir el trabajo.
#[tauri::command]
pub async fn get_icons(ids: Vec<String>, state: State<'_, AppState>) -> Result<Vec<IconResult>, String> {
    let mut results: Vec<IconResult> = Vec::with_capacity(ids.len());
    let mut pending: Vec<(String, AppEntry)> = Vec::new();

    {
        let icons = state.icons.lock().unwrap();
        let entries = state.entries.lock().unwrap();
        for id in ids {
            if let Some(cached) = icons.get(&id) {
                results.push(IconResult {
                    id,
                    data_url: cached.clone(),
                });
                continue;
            }
            let Some(entry) = entries.get(&id) else {
                continue;
            };
            pending.push((id, entry.clone()));
        }
    }

    if pending.is_empty() {
        return Ok(results);
    }

    let extracted = tauri::async_runtime::spawn_blocking(move || {
        pending
            .into_iter()
            .map(|(id, entry)| IconResult {
                id,
                data_url: icon::resolve_data_url(&entry),
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;

    {
        let mut icons = state.icons.lock().unwrap();
        for r in &extracted {
            icons.insert(r.id.clone(), r.data_url.clone());
        }
    }
    results.extend(extracted);
    Ok(results)
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowEnv {
    pub mica: bool,
    pub acrylic: bool,
}

/// Informa que efecto de fondo quedo activo, para ajustar la transparencia.
#[tauri::command]
pub fn window_env(state: State<'_, AppState>) -> WindowEnv {
    WindowEnv {
        mica: state.mica.load(Ordering::Relaxed),
        acrylic: state.acrylic.load(Ordering::Relaxed),
    }
}

/// Aplica el fondo «difuso» con el material nativo de DWM (Windows 11 22H2+).
/// La API antigua de desenfoque (SetWindowCompositionAttribute) parpadea al
/// arrastrar la ventana en Windows 11.
#[cfg(target_os = "windows")]
fn apply_soft_backdrop(window: &tauri::WebviewWindow) -> bool {
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMSBT_TRANSIENTWINDOW: i32 = 3;
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let res = unsafe {
        winapi::um::dwmapi::DwmSetWindowAttribute(
            hwnd.0 as winapi::shared::windef::HWND,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &DWMSBT_TRANSIENTWINDOW as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        )
    };
    res == 0
}

/// Cambia el efecto de fondo de la ventana: acrilico, mica, difuso o solido.
#[tauri::command]
pub fn set_window_effect(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
    dark: Option<bool>,
) -> Result<WindowEnv, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "No se encontró la ventana principal.".to_string())?;
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::clear_acrylic(&window);
        let _ = window_vibrancy::clear_mica(&window);
        let _ = window_vibrancy::clear_blur(&window);
        let (mut acrylic, mut mica) = (false, false);
        match mode.as_str() {
            "acrylic" => {
                acrylic = window_vibrancy::apply_acrylic(&window, None).is_ok();
                if !acrylic {
                    mica = window_vibrancy::apply_mica(&window, Some(dark.unwrap_or(true))).is_ok();
                }
            }
            "mica" => {
                mica = window_vibrancy::apply_mica(&window, Some(dark.unwrap_or(true))).is_ok();
            }
            "blur" => {
                // En Windows 11 el desenfoque antiguo parpadea al mover la ventana:
                // se usa el material nativo de DWM; si no esta disponible, el anterior.
                acrylic = apply_soft_backdrop(&window)
                    || window_vibrancy::apply_blur(&window, None).is_ok();
            }
            _ => {}
        }
        state.acrylic.store(acrylic, Ordering::Relaxed);
        state.mica.store(acrylic || mica, Ordering::Relaxed);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (mode, dark);
    }
    Ok(WindowEnv {
        mica: state.mica.load(Ordering::Relaxed),
        acrylic: state.acrylic.load(Ordering::Relaxed),
    })
}

/// Describe como se desinstalaria la app antes de pedir confirmacion.
#[tauri::command]
pub fn uninstall_plan(app_id: String, state: State<'_, AppState>) -> Result<UninstallPlan, String> {
    let entry = state
        .entries
        .lock()
        .unwrap()
        .get(&app_id)
        .cloned()
        .ok_or_else(|| "La aplicación ya no está en la lista.".to_string())?;
    uninstall::plan(&entry)
}

/// Desinstala la propia aplicacion: un ayudante espera a que la app cierre y
/// abre su desinstalador. La ventana se cierra sola a continuacion.
#[tauri::command]
pub fn start_self_uninstall(
    app: AppHandle,
    state: State<'_, AppState>,
    app_id: String,
) -> Result<(), String> {
    let entry = state
        .entries
        .lock()
        .unwrap()
        .get(&app_id)
        .cloned()
        .ok_or_else(|| "La aplicación ya no está en la lista.".to_string())?;
    if !uninstall::is_self(&entry) {
        return Err("Esta aplicación no es UnRUSTaller.".into());
    }
    uninstall::spawn_self_uninstall(&app, &entry)
}

/// Confirma y lanza la desinstalacion en segundo plano. Devuelve el trabajo al instante.
#[tauri::command]
pub fn start_uninstall(
    app: AppHandle,
    state: State<'_, AppState>,
    app_id: String,
    silent: bool,
    restore_point: Option<bool>,
) -> Result<UninstallJob, String> {
    let entry = state
        .entries
        .lock()
        .unwrap()
        .get(&app_id)
        .cloned()
        .ok_or_else(|| "La aplicación ya no está en la lista.".to_string())?;
    uninstall::start(app, &state, entry, silent, restore_point.unwrap_or(false))
}

/// Consulta el avance de un trabajo: estado, codigo de salida y tiempo transcurrido.
#[tauri::command]
pub fn uninstall_status(job_id: String, state: State<'_, AppState>) -> Result<UninstallJob, String> {
    let mut jobs = state.jobs.lock().unwrap();
    let job = jobs
        .get_mut(&job_id)
        .ok_or_else(|| "Trabajo de desinstalación desconocido.".to_string())?;
    if job.status == "running" {
        let now = cache::now_unix_ms();
        job.elapsed_ms = now.saturating_sub(job.started_unix_ms) as f64;
    }
    Ok(job.clone())
}

/// Pide cancelar un trabajo en curso. El hilo del trabajo termina el proceso
/// del desinstalador y marca el trabajo como cancelado.
#[tauri::command]
pub fn cancel_uninstall(job_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let mut jobs = state.jobs.lock().unwrap();
    let job = jobs
        .get_mut(&job_id)
        .ok_or_else(|| "Trabajo de desinstalación desconocido.".to_string())?;
    if job.status == "running" {
        state.cancels.lock().unwrap().insert(job_id);
        job.message = "Cancelando…".into();
    }
    Ok(())
}

/* ---------------- tamano real en disco ---------------- */

/// Devuelve los tamanos ya medidos y guardados en disco. No toca el disco duro.
#[tauri::command]
pub fn read_sizes(state: State<'_, AppState>) -> Vec<SizeEntry> {
    let sizes = state.sizes.lock().unwrap();
    sizes
        .iter()
        .filter(|(_, v)| v.bytes.is_some())
        .map(|(id, v)| SizeEntry {
            id: id.clone(),
            bytes: v.bytes,
        })
        .collect()
}

/// Mide en disco las apps pedidas. Las que ya tienen un tamano reciente se
/// devuelven desde la cache; las demas se caminan en un hilo aparte.
#[tauri::command]
pub async fn compute_sizes(app: AppHandle, ids: Vec<String>) -> Result<Vec<SizeEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let now = cache::now_unix_ms();

        let mut pending: Vec<AppEntry> = Vec::new();
        let mut result: Vec<SizeEntry> = Vec::new();
        {
            let entries = state.entries.lock().unwrap();
            let sizes = state.sizes.lock().unwrap();
            for id in &ids {
                if let Some(cached) = sizes.get(id) {
                    if now.saturating_sub(cached.checked_ms) < disk::SIZE_TTL_MS {
                        result.push(SizeEntry {
                            id: id.clone(),
                            bytes: cached.bytes,
                        });
                        continue;
                    }
                }
                if let Some(entry) = entries.get(id) {
                    pending.push(entry.clone());
                }
            }
        }

        if pending.is_empty() {
            return result;
        }

        let mut measured: Vec<SizeCacheEntry> = Vec::with_capacity(pending.len());
        for entry in &pending {
            let bytes = disk::install_dir(entry).and_then(|dir| disk::dir_size(&dir));
            measured.push(SizeCacheEntry { bytes, checked_ms: now });
        }

        {
            let mut sizes = state.sizes.lock().unwrap();
            for (entry, m) in pending.iter().zip(measured.into_iter()) {
                sizes.insert(entry.id.clone(), m);
            }
            let _ = disk::write_sizes_cache(&sizes);
        }

        for entry in pending {
            let bytes = state.sizes.lock().unwrap().get(&entry.id).and_then(|v| v.bytes);
            result.push(SizeEntry {
                id: entry.id.clone(),
                bytes,
            });
        }
        result
    })
    .await
    .map_err(|e| e.to_string())
}

/* ---------------- fecha de ultimo uso ---------------- */

/// Cruza las apps con el registro UserAssist de Windows y guarda el resultado.
#[tauri::command]
pub async fn compute_last_used(app: AppHandle) -> Result<Vec<LastUsed>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let entries: Vec<AppEntry> = state.entries.lock().unwrap().values().cloned().collect();
        let results = usage::match_last_used(&entries);
        let mut map = state.last_used.lock().unwrap();
        map.clear();
        for r in &results {
            map.insert(r.id.clone(), r.last_used_ms);
        }
        results
    })
    .await
    .map_err(|e| e.to_string())
}

/* ---------------- restos ---------------- */

/// Mueve a la papelera los restos seleccionados. Solo acepta rutas dentro de
/// las carpetas del sistema permitidas.
#[tauri::command]
pub fn clean_leftovers(paths: Vec<String>) -> CleanResult {
    disk::clean_leftovers(&paths)
}

/* ---------------- historial ---------------- */

/// Historial de desinstalaciones, de la mas reciente a la mas vieja.
#[tauri::command]
pub fn uninstall_history() -> Vec<HistoryEntry> {
    history::read()
}

#[tauri::command]
pub fn clear_history() -> Result<(), String> {
    history::clear().map_err(|e| e.to_string())
}

/* ---------------- actualizaciones (GitHub) ---------------- */

/// Consulta la ultima version publicada en GitHub y la compara con la actual.
#[tauri::command]
pub async fn check_update() -> Result<crate::update::UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(crate::update::check)
        .await
        .map_err(|e| e.to_string())?
}

/// Descarga el instalador de la ultima version, cierra la app y lo ejecuta.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || crate::update::install(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// Abre la pagina de versiones del repositorio en el navegador.
#[tauri::command]
pub fn open_release_page() -> Result<(), String> {
    crate::update::open_release_page()
}

/* ---------------- abrir carpeta de la app ---------------- */

#[cfg(target_os = "windows")]
fn open_in_explorer(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("explorer.exe");
    if path.is_file() {
        // Abre la carpeta y deja seleccionado el archivo.
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
    } else {
        cmd.raw_arg(format!("\"{}\"", path.display()));
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir la carpeta: {}", e))
}

/// Abre el Explorador en la carpeta de instalacion de la app o selecciona su
/// desinstalador. El destino se resuelve en el backend desde el registro.
#[tauri::command]
pub fn open_app_path(
    app_id: String,
    target: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let entry = state
        .entries
        .lock()
        .unwrap()
        .get(&app_id)
        .cloned()
        .ok_or_else(|| "La aplicación ya no está en la lista.".to_string())?;
    let path = match target.as_str() {
        "install" => {
            disk::install_dir(&entry).ok_or_else(|| "No se encontró la carpeta.".to_string())?
        }
        "uninstaller" => {
            disk::uninstaller_path(&entry).ok_or_else(|| "No se encontró el desinstalador.".to_string())?
        }
        _ => return Err("La aplicación ya no está en la lista.".into()),
    };
    #[cfg(target_os = "windows")]
    {
        open_in_explorer(&path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("No se pudo abrir la carpeta.".into())
    }
}
