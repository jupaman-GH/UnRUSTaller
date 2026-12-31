pub mod cache;
pub mod commands;
pub mod disk;
pub mod history;
pub mod icon;
pub mod model;
pub mod registry;
pub mod state;
pub mod uninstall;
pub mod update;
pub mod usage;

use std::sync::atomic::Ordering;

use tauri::Manager;

use crate::state::AppState;

/// Esquinas redondeadas nativas (Windows 11 22000+). DWM las quita solo al maximizar.
#[cfg(target_os = "windows")]
unsafe fn set_rounded_corners(hwnd: *mut std::ffi::c_void) {
    let hwnd = hwnd as winapi::shared::windef::HWND;
    use winapi::um::dwmapi::DwmSetWindowAttribute;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;
    let pref: i32 = DWMWCP_ROUND;
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const i32 as *const _,
        std::mem::size_of::<i32>() as u32,
    );
}

pub fn run() {
    // Modo auxiliar elevado: crea el punto de restauracion y termina sin abrir la app.
    if let Some(code) = uninstall::handle_restore_point_mode() {
        std::process::exit(code);
    }

    tauri::Builder::default()
        // Una sola instancia: al abrir la app de nuevo se enfoca la ventana existente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .manage(AppState::new())
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("no se encontro la ventana principal");

            // Efecto de fondo nativo: acrilico (desenfoque del escritorio) con
            // Mica como respaldo si el acrilico no esta disponible.
            #[cfg(target_os = "windows")]
            {
                let acrylic = window_vibrancy::apply_acrylic(&window, Some((14, 17, 26, 185))).is_ok();
                let mica = if acrylic {
                    false
                } else {
                    window_vibrancy::apply_mica(&window, Some(true)).is_ok()
                };
                let state = app.state::<AppState>();
                state.acrylic.store(acrylic, Ordering::Relaxed);
                state.mica.store(acrylic || mica, Ordering::Relaxed);

                if let Ok(hwnd) = window.hwnd() {
                    unsafe {
                        set_rounded_corners(hwnd.0);
                    }
                }
            }

            // Precarga las apps de la cache para poder resolver sus iconos.
            if let Some(file) = cache::read() {
                app.state::<AppState>().set_entries(&file.entries);
            }

            // La ventana estaba oculta para evitar el parpadeo blanco al abrir.
            let _ = window.show();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_version,
            commands::read_cache,
            commands::scan_registry,
            commands::get_icons,
            commands::window_env,
            commands::set_window_effect,
            commands::uninstall_plan,
            commands::start_self_uninstall,
            commands::start_uninstall,
            commands::uninstall_status,
            commands::cancel_uninstall,
            commands::read_sizes,
            commands::compute_sizes,
            commands::compute_last_used,
            commands::clean_leftovers,
            commands::uninstall_history,
            commands::clear_history,
            commands::check_update,
            commands::install_update,
            commands::open_release_page,
            commands::open_app_path
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar UnRUSTaller");
}
