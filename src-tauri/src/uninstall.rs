use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use winapi::shared::minwindef::DWORD;
use winapi::shared::ntdef::HANDLE;
use winapi::um::errhandlingapi::GetLastError;
use winapi::um::handleapi::CloseHandle;
use winapi::um::libloaderapi::{FreeLibrary, GetProcAddress, LoadLibraryW};
use winapi::um::processthreadsapi::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken, TerminateProcess,
};
use winapi::um::securitybaseapi::GetTokenInformation;
use winapi::um::shellapi::{
    CommandLineToArgvW, ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use winapi::um::synchapi::WaitForSingleObject;
use winapi::um::tlhelp32::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use winapi::um::winbase::{LocalFree, QueryFullProcessImageNameW};
use winapi::um::winnt::{
    TokenElevation, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TOKEN_ELEVATION,
    TOKEN_QUERY,
};

use crate::disk;
use crate::history::{self, HistoryEntry};
use crate::model::AppEntry;
use crate::state::AppState;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ERROR_CANCELLED: u32 = 1223;
const ERROR_ELEVATION_REQUIRED: i32 = 740;
/// Limite de espera del desinstalador: 15 minutos.
const MAX_WAIT: Duration = Duration::from_secs(15 * 60);

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

/// Estado visible de un trabajo de desinstalacion.
#[derive(Debug, Clone, Serialize)]
pub struct UninstallJob {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    /// Linea de comando que se ejecuta (solo para mostrar).
    pub command: String,
    pub silent: bool,
    /// Se pidio elevacion (aviso UAC).
    pub elevated: bool,
    /// "running" | "success" | "failed" | "cancelled"
    pub status: String,
    pub exit_code: Option<i32>,
    pub message: String,
    pub started_unix_ms: u64,
    pub elapsed_ms: f64,
    /// Se pidio crear un punto de restauracion antes de desinstalar.
    pub restore_point: bool,
    /// Resultado del punto de restauracion (creado o motivo del fallo).
    pub restore_note: Option<String>,
    /// Carpetas y accesos directos que quedaron tras desinstalar.
    pub leftovers: Vec<disk::Leftover>,
}

/// Plan que se muestra antes de confirmar.
#[derive(Debug, Clone, Serialize)]
pub struct UninstallPlan {
    pub app_id: String,
    pub app_name: String,
    pub silent_available: bool,
    pub requires_elevation: bool,
    /// La entrada es la propia aplicacion (UnRUSTaller).
    pub self_uninstall: bool,
    /// El desinstalador ya no existe en disco: solo queda la entrada del registro.
    pub files_missing: bool,
    pub command: String,
    pub silent_command: Option<String>,
}

struct CommandSpec {
    exe: OsString,
    args: Vec<OsString>,
    display: String,
}

enum RunResult {
    Exit(i32),
    Cancelled,
    Failed(String),
}

/// Indica si el proceso actual ya corre con permisos de administrador.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
        let mut size: DWORD = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as DWORD,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

fn is_msi(entry: &AppEntry) -> bool {
    entry.windows_installer
        || entry.kind == "msi"
        || entry
            .uninstall_string
            .as_deref()
            .map(|s| s.to_lowercase().contains("msiexec"))
            .unwrap_or(false)
}

fn find_guid(s: &str) -> Option<String> {
    let start = s.find('{')?;
    let end = s[start..].find('}')? + start;
    let g = &s[start..=end];
    if g.len() == 38 {
        Some(g.to_string())
    } else {
        None
    }
}

fn product_code(entry: &AppEntry) -> Option<String> {
    entry
        .uninstall_string
        .as_deref()
        .and_then(find_guid)
        .or_else(|| {
            let sub = entry.id.rsplit('\\').next().unwrap_or("");
            find_guid(sub)
        })
}

/// La app admite desinstalacion sin interfaz si declara QuietUninstallString
/// o si es MSI y se conoce su codigo de producto.
pub fn supports_silent(entry: &AppEntry) -> bool {
    if entry
        .quiet_uninstall_string
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    is_msi(entry) && product_code(entry).is_some()
}

/// Necesita elevacion cuando la app es de todos los usuarios (HKLM) y el
/// proceso actual no es administrador.
pub fn requires_elevation(entry: &AppEntry) -> bool {
    entry.hive == "HKLM" && !is_elevated()
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn split_command(raw: &str) -> Option<(OsString, Vec<OsString>)> {
    let line: Vec<u16> = raw.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut argc = 0i32;
        let argv = CommandLineToArgvW(line.as_ptr(), &mut argc);
        if argv.is_null() {
            return None;
        }
        let mut parts = Vec::new();
        for i in 0..argc {
            let p = *argv.offset(i as isize);
            let mut len = 0usize;
            while *p.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(p, len);
            parts.push(OsString::from_wide(slice));
        }
        LocalFree(argv as *mut _);
        if parts.is_empty() {
            return None;
        }
        let exe = parts.remove(0);
        Some((exe, parts))
    }
}

fn quote_arg(a: &OsStr) -> String {
    let s = a.to_string_lossy();
    if s.is_empty() {
        return "\"\"".to_string();
    }
    if s.contains(' ') || s.contains('\t') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

fn render_display(exe: &OsStr, args: &[OsString]) -> String {
    let mut out = quote_arg(exe);
    for a in args {
        out.push(' ');
        out.push_str(&quote_arg(a));
    }
    out
}

fn from_raw(raw: &str) -> Result<CommandSpec, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('"') && Path::new(trimmed).is_file() && !trimmed.contains(" /") {
        return Ok(CommandSpec {
            exe: OsString::from(trimmed),
            args: Vec::new(),
            display: trimmed.to_string(),
        });
    }
    let (exe, args) = split_command(trimmed)
        .ok_or_else(|| "No se pudo interpretar el comando de desinstalación.".to_string())?;
    let display = render_display(&exe, &args);
    Ok(CommandSpec { exe, args, display })
}

/// Arma el comando concreto para el modo pedido (normal o silencioso).
fn build_command(entry: &AppEntry, silent: bool) -> Result<CommandSpec, String> {
    if entry.no_remove {
        return Err("Esta aplicación está protegida por el sistema y no se puede desinstalar.".into());
    }

    if silent {
        if let Some(q) = entry
            .quiet_uninstall_string
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let spec = from_raw(q)?;
            return Ok(spec);
        }
        if is_msi(entry) {
            let code = product_code(entry)
                .ok_or_else(|| "No se encontró el código del producto MSI.".to_string())?;
            let args = vec![
                OsString::from("/x"),
                OsString::from(code),
                OsString::from("/qn"),
                OsString::from("/norestart"),
            ];
            let exe = OsString::from("msiexec.exe");
            let display = render_display(&exe, &args);
            return Ok(CommandSpec { exe, args, display });
        }
        return Err("Esta aplicación no declara una desinstalación silenciosa.".into());
    }

    let raw = entry
        .uninstall_string
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "La aplicación no tiene comando de desinstalación.".to_string())?;
    let mut spec = from_raw(raw)?;

    if is_msi(entry) {
        if let Some(code) = product_code(entry) {
            // MsiExec /I o /package abren modificar/reparar: se normaliza a /x.
            let args = vec![OsString::from("/x"), OsString::from(code)];
            let exe = OsString::from("msiexec.exe");
            let display = render_display(&exe, &args);
            spec = CommandSpec { exe, args, display };
        }
    }
    Ok(spec)
}

/// Indica si la entrada corresponde a esta misma aplicacion (UnRUSTaller).
/// Compara la carpeta del ejecutable en uso con la carpeta de instalacion
/// declarada y con la carpeta del desinstalador.
pub fn is_self(entry: &AppEntry) -> bool {
    let Some(cur) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| std::fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf())))
    else {
        return false;
    };
    if let Some(loc) = entry.install_location.as_deref() {
        let loc = loc.trim().trim_matches('"');
        if !loc.is_empty() {
            let dir = Path::new(loc);
            if std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()) == cur {
                return true;
            }
        }
    }
    if let Some(raw) = entry.uninstall_string.as_deref() {
        if let Ok(spec) = from_raw(raw) {
            if !spec.exe.to_string_lossy().to_lowercase().contains("msiexec") {
                let exe = Path::new(&spec.exe);
                if let Some(dir) = exe.parent().filter(|d| !d.as_os_str().is_empty()) {
                    if std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()) == cur {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn plan(entry: &AppEntry) -> Result<UninstallPlan, String> {
    let normal = build_command(entry, false)?;
    let silent_available = supports_silent(entry);
    let silent_command = if silent_available {
        build_command(entry, true).ok().map(|s| s.display)
    } else {
        None
    };
    Ok(UninstallPlan {
        app_id: entry.id.clone(),
        app_name: entry.name.clone(),
        silent_available,
        requires_elevation: requires_elevation(entry),
        self_uninstall: is_self(entry),
        files_missing: uninstaller_missing(entry, &normal),
        command: normal.display,
        silent_command,
    })
}

struct Outcome {
    status: &'static str,
    exit_code: Option<i32>,
    message: String,
}

fn outcome_from_exit(code: i32) -> Outcome {
    match code {
        0 => Outcome {
            status: "success",
            exit_code: Some(0),
            message: "Desinstalación completada.".into(),
        },
        3010 => Outcome {
            status: "success",
            exit_code: Some(code),
            message: "Desinstalación completada. Reinicia el equipo para terminar.".into(),
        },
        1641 => Outcome {
            status: "success",
            exit_code: Some(code),
            message: "Desinstalación completada. El equipo se reiniciará.".into(),
        },
        1602 => Outcome {
            status: "cancelled",
            exit_code: Some(code),
            message: "Cancelada por el usuario.".into(),
        },
        1603 => Outcome {
            status: "failed",
            exit_code: Some(code),
            message: "El desinstalador informó un error fatal (1603).".into(),
        },
        1223 => Outcome {
            status: "cancelled",
            exit_code: Some(code),
            message: "Cancelada: no se concedió el permiso de administrador.".into(),
        },
        other => Outcome {
            status: "failed",
            exit_code: Some(other),
            message: format!("El desinstalador terminó con código {}.", other),
        },
    }
}

const UNINSTALL_SUBKEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

/// Indica si la app sigue instalada: la clave de desinstalacion existe y
/// conserva su nombre visible. Algunos desinstaladores (Steam) dejan la clave
/// vacia al quitar la app; sin DisplayName ya no cuenta como instalada.
fn entry_key_exists(id: &str) -> bool {
    let mut parts = id.splitn(3, '\\');
    let (Some(hive), Some(view), Some(subkey)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if subkey.is_empty() {
        return false;
    }
    let root = match hive {
        "HKLM" => winreg::enums::HKEY_LOCAL_MACHINE,
        "HKCU" => winreg::enums::HKEY_CURRENT_USER,
        _ => return false,
    };
    let view_flag = if view == "32" {
        winreg::enums::KEY_WOW64_32KEY
    } else {
        winreg::enums::KEY_WOW64_64KEY
    };
    let Ok(base) = winreg::RegKey::predef(root)
        .open_subkey_with_flags(UNINSTALL_SUBKEY, winreg::enums::KEY_READ | view_flag)
    else {
        return false;
    };
    let Ok(key) = base.open_subkey_with_flags(subkey, winreg::enums::KEY_READ | view_flag)
    else {
        return false;
    };
    let name: String = match key.get_value("DisplayName") {
        Ok(v) => v,
        Err(_) => return false,
    };
    !name.trim().is_empty()
}

/// Indica si el ejecutable del desinstalador ya no existe en disco. En ese
/// caso la app solo conserva su entrada en el registro.
fn uninstaller_missing(entry: &AppEntry, spec: &CommandSpec) -> bool {
    if spec.exe.to_string_lossy().to_lowercase().contains("msiexec") {
        return false;
    }
    let exe = Path::new(&spec.exe);
    if exe.is_file() {
        return false;
    }
    match exe.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => true,
        // Solo el nombre: se busca en la carpeta de instalacion declarada.
        _ => match working_dir(entry) {
            Some(dir) => !Path::new(&dir).join(exe).is_file(),
            None => false,
        },
    }
}

/// Devuelve (raiz, vista, subclave) de un id de entrada del registro.
fn entry_key_parts(id: &str) -> Option<(winreg::HKEY, u8, String)> {
    let mut parts = id.splitn(3, '\\');
    let (Some(hive), Some(view), Some(subkey)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if subkey.is_empty() {
        return None;
    }
    let root = match hive {
        "HKLM" => winreg::enums::HKEY_LOCAL_MACHINE,
        "HKCU" => winreg::enums::HKEY_CURRENT_USER,
        _ => return None,
    };
    let view_num: u8 = match view {
        "32" => 32,
        "64" => 64,
        _ => return None,
    };
    Some((root, view_num, subkey.to_string()))
}

/// Quita la clave de desinstalacion de la app del registro, igual que hace el
/// panel de control de Windows cuando los archivos ya no existen. Si la clave
/// es de todos los usuarios y no hay permisos, se pide elevacion (UAC) y se
/// usa reg.exe.
pub fn remove_entry_key(id: &str) -> Result<(), String> {
    let Some((root, view, subkey)) = entry_key_parts(id) else {
        return Err("No se pudo leer la clave del registro de la aplicación.".into());
    };
    let flag = if view == 32 {
        winreg::enums::KEY_WOW64_32KEY
    } else {
        winreg::enums::KEY_WOW64_64KEY
    };
    if id.starts_with("HKLM\\") && !is_elevated() {
        let path = format!("HKLM\\{}\\{}", UNINSTALL_SUBKEY, subkey);
        let args = vec![
            OsString::from("delete"),
            OsString::from(&path),
            OsString::from("/f"),
            OsString::from(if view == 32 { "/reg:32" } else { "/reg:64" }),
        ];
        return match run_elevated_raw(OsStr::new("reg.exe"), &args, None, None, &|| false) {
            RunResult::Exit(0) => Ok(()),
            RunResult::Exit(_) => Err("No se pudo quitar la entrada del registro.".into()),
            RunResult::Cancelled => {
                Err("Cancelada: no se concedió el permiso de administrador.".into())
            }
            RunResult::Failed(msg) => Err(msg),
        };
    }
    let base = winreg::RegKey::predef(root)
        .open_subkey_with_flags(UNINSTALL_SUBKEY, winreg::enums::KEY_ALL_ACCESS | flag)
        .map_err(|_| "No se pudo abrir la clave de desinstalación del registro.".to_string())?;
    match base.delete_subkey_all(&subkey) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("No se pudo quitar la entrada del registro.".into()),
    }
}

/// Lista (pid, nombre) de los procesos abiertos; el nombre va en minusculas.
fn process_list() -> Vec<(u32, String)> {
    let mut list = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == (-1isize as HANDLE) {
            return list;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as DWORD;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let len = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let name = OsString::from_wide(&pe.szExeFile[..len])
                    .to_string_lossy()
                    .to_lowercase();
                list.push((pe.th32ProcessID, name));
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    list
}

#[cfg(test)]
fn process_names() -> Vec<String> {
    process_list().into_iter().map(|(_, n)| n).collect()
}

/// Nombres tipicos de un desinstalador en curso. Algunos (NSIS, instaladores
/// web) se copian a una carpeta temporal y relanzan otra copia.
fn matches_uninstaller_name(n: &str, exe_name: &str) -> bool {
    n == exe_name
        || (n.starts_with("au_") && n.ends_with(".exe"))
        || n.starts_with("unins")
        || n.starts_with("~nsu")
}

/// Indica si el desinstalador sigue abierto.
#[cfg(test)]
fn uninstaller_active(exe_name: &str) -> bool {
    process_names()
        .iter()
        .any(|n| matches_uninstaller_name(n, exe_name))
}

/// Indica si hay un desinstalador abierto que no estaba antes de empezar.
/// Asi no se confunde con lanzadores que ya estaban corriendo, como el de Epic.
fn uninstaller_active_new(exe_name: &str, preexisting: &[u32]) -> bool {
    process_list()
        .iter()
        .any(|(pid, n)| !preexisting.contains(pid) && matches_uninstaller_name(n, exe_name))
}

/// Indica si la desinstalacion la hace un lanzador por protocolo (Epic Games).
/// Ese lanzador queda abierto en segundo plano y muestra sus propios avisos.
fn is_launcher_protocol(spec: &CommandSpec) -> bool {
    let exe = spec.exe.to_string_lossy().to_lowercase();
    if exe.contains("epicgameslauncher") {
        return true;
    }
    spec.args.iter().any(|a| {
        let s = a.to_string_lossy().to_lowercase();
        s.contains("epicgames.launcher://") || s.contains("com.epicgames.launcher")
    })
}

/// Tamano total de una carpeta, sin seguir enlaces. None si no existe.
fn dir_size(dir: &Path) -> Option<u64> {
    let meta = std::fs::metadata(dir).ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total = total.saturating_add(m.len());
            }
        }
    }
    Some(total)
}

/// Cierra los procesos que se ejecutan desde la carpeta de la aplicacion
/// (el juego abierto, por ejemplo) para que sus archivos no esten en uso.
/// Devuelve cuantos procesos se cerraron.
fn terminate_processes_in(dir: &Path) -> usize {
    let dir_norm = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut prefix = dir_norm.to_string_lossy().to_lowercase();
    if !prefix.ends_with('\\') {
        prefix.push('\\');
    }
    let self_pid = std::process::id();
    let mut closed = 0usize;
    for (pid, _) in process_list() {
        if pid == self_pid || pid <= 4 {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                continue;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 {
                let path = OsString::from_wide(&buf[..len as usize])
                    .to_string_lossy()
                    .to_lowercase();
                if path.starts_with(&prefix)
                    && !path.contains("unrustaller")
                    && TerminateProcess(h, 1) != 0
                {
                    closed += 1;
                }
            }
            CloseHandle(h);
        }
    }
    closed
}

/// Cierra los procesos cuyo nombre coincida con el dado (en minusculas).
/// Se usa para cerrar el lanzador de Epic antes de abrirlo otra vez, porque
/// el proceso viejo puede tener la carpeta del juego como directorio actual
/// y bloquear su cambio de nombre.
fn terminate_process_named(name: &str) -> usize {
    let name = name.to_lowercase();
    let self_pid = std::process::id();
    let mut closed = 0usize;
    for (pid, pname) in process_list() {
        if pid == self_pid || pid <= 4 || pname != name {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                if TerminateProcess(h, 1) != 0 {
                    closed += 1;
                }
                CloseHandle(h);
            }
        }
    }
    closed
}

fn working_dir(entry: &AppEntry) -> Option<OsString> {
    let loc = entry.install_location.as_deref()?.trim().trim_matches('"');
    if !loc.is_empty() && Path::new(loc).is_dir() {
        Some(OsString::from(loc))
    } else {
        None
    }
}

fn run_direct(entry: &AppEntry, spec: &CommandSpec, cancel: &dyn Fn() -> bool) -> RunResult {
    if cancel() {
        return RunResult::Cancelled;
    }
    let mut cmd = Command::new(&spec.exe);
    cmd.args(&spec.args);
    cmd.creation_flags(CREATE_NO_WINDOW);
    // No se usa la carpeta de la app como directorio actual: si el
    // desinstalador intenta renombrar o borrar esa carpeta, Windows lo
    // bloquea (error 32) porque es el directorio actual de un proceso.
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) {
                return run_elevated(entry, spec, cancel);
            }
            return RunResult::Failed(format!("No se pudo iniciar el desinstalador: {}", e));
        }
    };

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return RunResult::Exit(status.code().unwrap_or(-1)),
            Ok(None) => {
                if cancel() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return RunResult::Cancelled;
                }
                if started.elapsed() > MAX_WAIT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return RunResult::Failed(
                        "La desinstalación tardó demasiado y se canceló.".into(),
                    );
                }
                // Si la clave de desinstalacion desaparece, la app ya se quito
                // aunque el proceso lanzado siga vivo (p. ej. el cliente de
                // Steam, que sigue abierto tras desinstalar un juego).
                if !entry_key_exists(&entry.id) {
                    let grace = Instant::now();
                    while grace.elapsed() < Duration::from_secs(5) {
                        if let Ok(Some(status)) = child.try_wait() {
                            return RunResult::Exit(status.code().unwrap_or(0));
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    return RunResult::Exit(0);
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => {
                return RunResult::Failed(format!("No se pudo esperar al desinstalador: {}", e));
            }
        }
    }
}

fn run_elevated(entry: &AppEntry, spec: &CommandSpec, cancel: &dyn Fn() -> bool) -> RunResult {
    if cancel() {
        return RunResult::Cancelled;
    }
    run_elevated_raw(
        &spec.exe,
        &spec.args,
        None,
        Some(&entry.id),
        cancel,
    )
}

/// Ejecuta un programa con permisos de administrador (aviso UAC) y espera a que termine.
/// Si watch_key tiene una clave de registro y esta desaparece, termina como exito
/// aunque el proceso siga abierto (lanzadores que quedan corriendo como clientes).
fn run_elevated_raw(
    exe: &OsStr,
    args: &[OsString],
    dir: Option<&OsStr>,
    watch_key: Option<&str>,
    cancel: &dyn Fn() -> bool,
) -> RunResult {
    let verb = wide(OsStr::new("runas"));
    let file = wide(exe);
    let params_str = args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let params = wide(OsStr::new(&params_str));
    let dir_w = dir.map(wide);

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as DWORD;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = if params_str.is_empty() {
        std::ptr::null()
    } else {
        params.as_ptr()
    };
    info.lpDirectory = dir_w.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null());
    info.nShow = 1; // SW_SHOWNORMAL

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return RunResult::Cancelled;
        }
        return RunResult::Failed(format!(
            "Windows no pudo iniciar el proceso elevado (error {}).",
            err
        ));
    }
    if info.hProcess.is_null() {
        // El proceso terminó antes de que se pudiera tomar su handle.
        return RunResult::Exit(0);
    }

    let result = wait_elevated(info.hProcess, watch_key, cancel);
    unsafe {
        CloseHandle(info.hProcess);
    }
    result
}

/// Espera al proceso elevado. Comprueba la clave de registro cada 200 ms.
fn wait_elevated(handle: HANDLE, watch_key: Option<&str>, cancel: &dyn Fn() -> bool) -> RunResult {
    let started = Instant::now();
    loop {
        if cancel() {
            unsafe {
                TerminateProcess(handle, 1);
            }
            return RunResult::Cancelled;
        }
        let waited = unsafe { WaitForSingleObject(handle, 200) };
        if waited == 0 {
            let mut code: DWORD = 0;
            let got = unsafe { GetExitCodeProcess(handle, &mut code) };
            return if got != 0 {
                RunResult::Exit(code as i32)
            } else {
                RunResult::Failed("No se pudo leer el resultado del desinstalador.".into())
            };
        }
        if started.elapsed() > MAX_WAIT {
            unsafe {
                TerminateProcess(handle, 1);
            }
            return RunResult::Failed("La desinstalación tardó demasiado y se canceló.".into());
        }
        if let Some(id) = watch_key {
            if !entry_key_exists(id) {
                let grace = Instant::now();
                while grace.elapsed() < Duration::from_secs(5) {
                    if unsafe { WaitForSingleObject(handle, 200) } == 0 {
                        break;
                    }
                }
                return RunResult::Exit(0);
            }
        }
    }
}

/// Lanza un desinstalador por protocolo (Epic Games) sin esperar su proceso:
/// el lanzador queda abierto en segundo plano y el resultado se vigila luego.
fn run_launcher(_entry: &AppEntry, spec: &CommandSpec, elevated: bool) -> RunResult {
    // Cierra el lanzador si ya esta abierto: asi el nuevo proceso arranca sin
    // la carpeta del juego como directorio actual y puede renombrarla.
    let exe_name = Path::new(&spec.exe)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if terminate_process_named(&exe_name) > 0 {
        for _ in 0..20 {
            if process_list().iter().all(|(_, n)| *n != exe_name) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let verb = wide(OsStr::new(if elevated { "runas" } else { "open" }));
    let file = wide(&spec.exe);
    let params_str = spec
        .args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let params = wide(OsStr::new(&params_str));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as DWORD;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = if params_str.is_empty() {
        std::ptr::null()
    } else {
        params.as_ptr()
    };
    // Sin carpeta de trabajo: el lanzador no puede quedar dentro de la
    // carpeta del juego, porque Epic necesita renombrarla para desinstalar.
    info.lpDirectory = std::ptr::null();
    info.nShow = 1;
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return RunResult::Cancelled;
        }
        return RunResult::Failed(format!(
            "Windows no pudo iniciar el desinstalador (error {}).",
            err
        ));
    }
    if !info.hProcess.is_null() {
        unsafe {
            CloseHandle(info.hProcess);
        }
    }
    RunResult::Exit(0)
}

fn run_command(
    entry: &AppEntry,
    spec: &CommandSpec,
    elevated: bool,
    cancel: &dyn Fn() -> bool,
) -> Outcome {
    if is_launcher_protocol(spec) {
        return match run_launcher(entry, spec, elevated) {
            RunResult::Exit(code) => outcome_from_exit(code),
            RunResult::Cancelled => Outcome {
                status: "cancelled",
                exit_code: None,
                message: "Cancelada: no se concedió el permiso de administrador.".into(),
            },
            RunResult::Failed(msg) => Outcome {
                status: "failed",
                exit_code: None,
                message: msg,
            },
        };
    }
    let raw = if elevated {
        match run_elevated(entry, spec, cancel) {
            RunResult::Exit(code) => outcome_from_exit(code),
            RunResult::Cancelled => Outcome {
                status: "cancelled",
                exit_code: None,
                message: "Cancelada: no se concedió el permiso de administrador.".into(),
            },
            RunResult::Failed(msg) => Outcome {
                status: "failed",
                exit_code: None,
                message: msg,
            },
        }
    } else {
        match run_direct(entry, spec, cancel) {
            RunResult::Exit(code) => outcome_from_exit(code),
            RunResult::Cancelled => Outcome {
                status: "cancelled",
                exit_code: None,
                message: "Cancelada por el usuario.".into(),
            },
            RunResult::Failed(msg) => Outcome {
                status: "failed",
                exit_code: None,
                message: msg,
            },
        }
    };
    raw
}

/// Crea el trabajo, lo registra en el estado y lanza el desinstalador en un hilo.
fn set_job_message(app: &AppHandle, job_id: &str, message: &str) {
    let state = app.state::<AppState>();
    let mut jobs = state.jobs.lock().unwrap();
    if let Some(j) = jobs.get_mut(job_id) {
        j.message = message.to_string();
    }
}

/// Argumento interno: el ejecutable se relanza a si mismo elevado para crear
/// el punto de restauracion sin pasar por PowerShell.
const RESTORE_POINT_ARG: &str = "--create-restore-point";

#[repr(C)]
struct RestorePointInfo {
    dw_event_type: DWORD,
    dw_restore_pt_type: DWORD,
    ll_sequence_number: i64,
    sz_description: [u16; 256],
}

#[repr(C)]
struct StateMgrStatus {
    n_status: DWORD,
    ll_sequence_number: i64,
}

/// Crea un punto de restauracion llamando directamente a SrSetRestorePointW
/// (srclient.dll), la funcion nativa de Windows que usa Checkpoint-Computer.
/// Devuelve el codigo de estado de Windows (0 = creado).
fn sr_set_restore_point(description: &str) -> u32 {
    type SrSetRestorePointW =
        unsafe extern "system" fn(*mut RestorePointInfo, *mut StateMgrStatus) -> i32;
    const BEGIN_SYSTEM_CHANGE: DWORD = 100;
    const MODIFY_SETTINGS: DWORD = 12;

    let dll: Vec<u16> = OsStr::new("srclient.dll")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module.is_null() {
            return GetLastError();
        }
        let proc = GetProcAddress(module, b"SrSetRestorePointW\0".as_ptr() as *const i8);
        if proc.is_null() {
            let err = GetLastError();
            FreeLibrary(module);
            return err;
        }
        let f: SrSetRestorePointW = std::mem::transmute(proc);

        let mut info = RestorePointInfo {
            dw_event_type: BEGIN_SYSTEM_CHANGE,
            dw_restore_pt_type: MODIFY_SETTINGS,
            ll_sequence_number: 0,
            sz_description: [0u16; 256],
        };
        let wide_desc: Vec<u16> = description.encode_utf16().take(255).collect();
        info.sz_description[..wide_desc.len()].copy_from_slice(&wide_desc);
        let mut status = StateMgrStatus {
            n_status: 0,
            ll_sequence_number: 0,
        };

        let ok = f(&mut info, &mut status);
        FreeLibrary(module);
        if ok != 0 && status.n_status == 0 {
            0
        } else if status.n_status != 0 {
            status.n_status
        } else {
            GetLastError()
        }
    }
}

/// Modo auxiliar: si el proceso se inicio con --create-restore-point, crea el
/// punto de restauracion y devuelve el codigo de salida para terminar el proceso.
pub fn handle_restore_point_mode() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == RESTORE_POINT_ARG {
            let name = args.next().unwrap_or_default();
            let code = sr_set_restore_point(&name);
            return Some(if code == 0 { 0 } else { 1 });
        }
    }
    None
}

/// Crea un punto de restauracion del sistema con la API nativa de Windows,
/// con permisos de administrador.
fn create_restore_point(name: &str, cancel: &dyn Fn() -> bool) -> Result<(), String> {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let desc = format!("UnRUSTaller: {}", clean.trim());

    if cancel() {
        return Err("Cancelada la creación del punto de restauración.".into());
    }
    let code = if is_elevated() {
        sr_set_restore_point(&desc)
    } else {
        let exe = std::env::current_exe()
            .map_err(|e| format!("No se pudo localizar el ejecutable: {}", e))?;
        let args: Vec<OsString> = vec![OsString::from(RESTORE_POINT_ARG), OsString::from(&desc)];
        match run_elevated_raw(exe.as_os_str(), &args, None, None, cancel) {
            RunResult::Exit(0) => 0,
            RunResult::Exit(c) => c as u32,
            RunResult::Cancelled => {
                return Err("Cancelada la creación del punto de restauración.".into())
            }
            RunResult::Failed(msg) => return Err(msg),
        }
    };
    if code == 0 {
        Ok(())
    } else {
        Err("No se pudo crear el punto de restauración. Puede que la protección del sistema esté desactivada, que ya se haya creado uno hoy o que falten permisos de administrador.".into())
    }
}

fn spawn_job(
    app: AppHandle,
    state: &AppState,
    entry: AppEntry,
    silent: bool,
    spec: CommandSpec,
    elevated: bool,
    restore_point: bool,
) -> UninstallJob {
    let started = crate::cache::now_unix_ms();
    let id = format!("job-{}-{}", started, JOB_SEQ.fetch_add(1, Ordering::Relaxed));
    let missing = uninstaller_missing(&entry, &spec);
    let job = UninstallJob {
        id: id.clone(),
        app_id: entry.id.clone(),
        app_name: entry.name.clone(),
        command: spec.display.clone(),
        silent,
        elevated,
        status: "running".into(),
        exit_code: None,
        message: if missing {
            "Quitando la entrada del registro…".into()
        } else if elevated {
            "Esperando permiso de administrador (UAC)…".into()
        } else if silent {
            "Desinstalando en silencio…".into()
        } else {
            "Iniciando el desinstalador…".into()
        },
        started_unix_ms: started,
        elapsed_ms: 0.0,
        restore_point,
        restore_note: None,
        leftovers: Vec::new(),
    };
    {
        let mut jobs = state.jobs.lock().unwrap();
        jobs.insert(id.clone(), job.clone());
    }

    let job_id = id.clone();
    std::thread::spawn(move || {
        let started_instant = Instant::now();
        let cancel = || {
            app.state::<AppState>()
                .cancels
                .lock()
                .unwrap()
                .contains(&job_id)
        };

        // Punto de restauracion opcional. Si falla, se sigue con la desinstalacion.
        // No aplica si solo se quita la entrada huerfana del registro.
        let mut restore_note: Option<String> = None;
        if restore_point && !missing {
            set_job_message(&app, &job_id, "Creando punto de restauración…");
            match create_restore_point(&entry.name, &cancel) {
                Ok(()) => restore_note = Some("Punto de restauración creado.".to_string()),
                Err(e) => restore_note = Some(e),
            }
            let next = if elevated {
                "Esperando permiso de administrador (UAC)…"
            } else if silent {
                "Desinstalando en silencio…"
            } else {
                "Iniciando el desinstalador…"
            };
            set_job_message(&app, &job_id, next);
        }

        let exe_name = Path::new(&spec.exe)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase());
        let is_msi_cmd = spec.exe.to_string_lossy().to_lowercase().contains("msiexec");
        let launcher_like = is_launcher_protocol(&spec);
        let preexisting: Vec<u32> = exe_name
            .as_deref()
            .map(|n| {
                process_list()
                    .into_iter()
                    .filter(|(_, name)| matches_uninstaller_name(name, n))
                    .map(|(pid, _)| pid)
                    .collect()
            })
            .unwrap_or_default();

        // Cierra procesos abiertos desde la carpeta de la app (p. ej. el juego)
        // para que el desinstalador no falle por archivos en uso.
        if !missing {
            if let Some(dir) = working_dir(&entry) {
                if terminate_processes_in(Path::new(&dir)) > 0 {
                    set_job_message(&app, &job_id, "Se cerraron procesos de la aplicación antes de desinstalar.");
                    std::thread::sleep(Duration::from_millis(700));
                }
            }
        }

        let mut outcome = if missing {
            // Los archivos ya no existen: se quita la entrada del registro, como
            // hace el panel de control de Windows en ese caso.
            match remove_entry_key(&entry.id) {
                Ok(()) => Outcome {
                    status: "success",
                    exit_code: Some(0),
                    message: "Los archivos de la aplicación ya no estaban. Se quitó su registro para que no aparezca en la lista.".into(),
                },
                Err(msg) => Outcome {
                    status: if msg.starts_with("Cancelada") { "cancelled" } else { "failed" },
                    exit_code: None,
                    message: msg,
                },
            }
        } else {
            run_command(&entry, &spec, elevated, &cancel)
        };

        // MSI: si Windows ya no conoce el producto (1605/1606), la entrada
        // quedo huerfana y se quita igual que en el caso anterior.
        if outcome.status == "failed"
            && matches!(outcome.exit_code, Some(1605) | Some(1606))
            && entry_key_exists(&entry.id)
            && remove_entry_key(&entry.id).is_ok()
        {
            outcome = Outcome {
                status: "success",
                exit_code: outcome.exit_code,
                message: "Los archivos de la aplicación ya no estaban. Se quitó su registro para que no aparezca en la lista.".into(),
            };
        }

        // Si el desinstalador devolvio error pero la clave ya no existe, la app
        // si se quito: cuenta como exito.
        if outcome.status == "failed" && !entry_key_exists(&entry.id) {
            outcome = Outcome {
                status: "success",
                exit_code: outcome.exit_code,
                message: "Desinstalación completada.".into(),
            };
        }

        // Algunos desinstaladores abren su propia ventana (o relanzan una copia
        // elevada) y el proceso lanzado termina antes de tiempo. Mientras el
        // desinstalador siga abierto se espera; cuando la clave desaparece, exito.
        // Si no hay desinstalador abierto y la clave sigue, es incompleta.
        if outcome.status == "success" && entry_key_exists(&entry.id) {
            let wait_msg = if launcher_like {
                "Esperando a que el iniciador termine la desinstalación…"
            } else {
                "Esperando a que termine el desinstalador…"
            };
            set_job_message(&app, &job_id, wait_msg);
            let install_dir = working_dir(&entry).map(std::path::PathBuf::from);
            let mut gone = false;
            let mut was_cancelled = false;
            let mut idle_ms: u64 = 0;
            // Para lanzadores (Epic): siguen abiertos en segundo plano aunque
            // fallen, asi que se vigila el tamano de la carpeta. Si no cambia
            // durante 20 s, se da por incompleta en vez de esperar 15 min.
            let mut launcher_ms: u64 = 0;
            let mut size_check_ms: u64 = 0;
            let mut size_stable_ms: u64 = 0;
            let mut last_size = install_dir.as_deref().and_then(dir_size);
            loop {
                if cancel() {
                    was_cancelled = true;
                    break;
                }
                if !entry_key_exists(&entry.id) {
                    gone = true;
                    break;
                }
                if started_instant.elapsed() > MAX_WAIT {
                    break;
                }
                let active = if launcher_like {
                    launcher_ms += 250;
                    if let Some(dir) = install_dir.as_deref() {
                        size_check_ms += 250;
                        if size_check_ms >= 1500 {
                            size_check_ms = 0;
                            let now_size = dir_size(dir);
                            if now_size != last_size {
                                last_size = now_size;
                                size_stable_ms = 0;
                            } else {
                                size_stable_ms += 1500;
                            }
                        }
                        launcher_ms < 25_000 && size_stable_ms < 20_000
                    } else {
                        launcher_ms < 25_000
                    }
                } else {
                    !is_msi_cmd
                        && exe_name
                            .as_deref()
                            .map(|n| uninstaller_active_new(n, &preexisting))
                            .unwrap_or(false)
                };
                if active {
                    idle_ms = 0;
                } else {
                    idle_ms += 250;
                    if idle_ms >= 6000 {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            if was_cancelled {
                outcome = Outcome {
                    status: "cancelled",
                    exit_code: None,
                    message: "Cancelada por el usuario.".into(),
                };
            } else if !gone {
                outcome = Outcome {
                    status: "incomplete",
                    exit_code: outcome.exit_code,
                    message: format!(
                        "El desinstalador terminó, pero {} sigue instalada. Cierra la aplicación o su ventana de error y vuelve a intentarlo.",
                        entry.name
                    ),
                };
            }
        } else if outcome.status == "failed" && entry_key_exists(&entry.id) {
            outcome.message.push_str(" La aplicación sigue instalada.");
        }

        // Restos que quedaron tras una desinstalacion correcta.
        let leftovers = if outcome.status == "success" {
            disk::find_leftovers(&entry.name, entry.install_location.as_deref())
        } else {
            Vec::new()
        };
        if let Some(note) = restore_note.as_deref() {
            if !note.starts_with("Punto de restauración creado") {
                outcome.message = format!("{} {}", note, outcome.message);
            }
        }

        let elapsed_ms = started_instant.elapsed().as_secs_f64() * 1000.0;
        let finished_ms = crate::cache::now_unix_ms();
        let leftovers_bytes: u64 = leftovers.iter().map(|l| l.bytes).sum();
        let _ = history::add(HistoryEntry {
            id: job_id.clone(),
            app_id: entry.id.clone(),
            app_name: entry.name.clone(),
            publisher: entry.publisher.clone(),
            status: outcome.status.to_string(),
            message: outcome.message.clone(),
            exit_code: outcome.exit_code,
            silent,
            elevated,
            restore_point,
            restore_note: restore_note.clone(),
            leftovers_bytes,
            started_unix_ms: started,
            finished_unix_ms: finished_ms,
            elapsed_ms,
        });

        let state = app.state::<AppState>();
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(j) = jobs.get_mut(&job_id) {
            j.status = outcome.status.to_string();
            j.exit_code = outcome.exit_code;
            j.message = outcome.message;
            j.elapsed_ms = elapsed_ms;
            j.restore_note = restore_note;
            j.leftovers = leftovers;
        }
        drop(jobs);
        state.cancels.lock().unwrap().remove(&job_id);
    });

    job
}

/// Desinstala la propia aplicacion. Lanza el desinstalador normal (con interfaz
/// y, si hace falta, UAC) y cierra la app enseguida; el desinstalador espera o
/// cierra el proceso si aun esta abierto.
pub fn spawn_self_uninstall(app: &AppHandle, entry: &AppEntry) -> Result<(), String> {
    let spec = build_command(entry, false)?;
    let elevated = requires_elevation(entry);
    let verb = wide(OsStr::new(if elevated { "runas" } else { "open" }));
    let file = wide(&spec.exe);
    let params_str = spec
        .args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let params = wide(OsStr::new(&params_str));
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            if params_str.is_empty() {
                std::ptr::null()
            } else {
                params.as_ptr()
            },
            std::ptr::null(),
            1,
        )
    };
    if r as isize <= 32 {
        return Err("No se pudo iniciar el desinstalador.".into());
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        handle.exit(0);
    });
    Ok(())
}

/// Punto de entrada usado por los comandos de Tauri.
pub fn start(
    app: AppHandle,
    state: &AppState,
    entry: AppEntry,
    silent: bool,
    restore_point: bool,
) -> Result<UninstallJob, String> {
    if is_self(&entry) {
        return Err("UnRUSTaller no puede desinstalarse mientras sigue abierta. Usa el botón Desinstalar de su ficha.".into());
    }
    let normal = build_command(&entry, false);
    let missing = normal
        .as_ref()
        .map(|s| uninstaller_missing(&entry, s))
        .unwrap_or(false);
    if silent && !supports_silent(&entry) && !missing {
        return Err("Esta aplicación no declara desinstalación silenciosa.".into());
    }
    let spec = if silent && !missing {
        build_command(&entry, silent)?
    } else {
        normal?
    };
    let elevated = requires_elevation(&entry);
    Ok(spawn_job(app, state, entry, silent, spec, elevated, restore_point))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(uninstall: &str, quiet: Option<&str>, msi: bool) -> AppEntry {
        AppEntry {
            id: "HKLM\\64\\{11111111-2222-3333-4444-555555555555}".into(),
            name: "Ejemplo".into(),
            version: Some("1.0".into()),
            publisher: Some("Editor".into()),
            install_location: None,
            uninstall_string: Some(uninstall.into()),
            quiet_uninstall_string: quiet.map(|s| s.to_string()),
            install_date: None,
            estimated_size_kb: None,
            display_icon: None,
            url: None,
            kind: if msi { "msi".into() } else { "exe".into() },
            registry_view: 64,
            hive: "HKLM".into(),
            windows_installer: msi,
            no_remove: false,
            removable: true,
        }
    }

    #[test]
    fn msi_silent_normalizes_to_x_and_qn() {
        let e = sample("MsiExec.exe /I{11111111-2222-3333-4444-555555555555}", None, true);
        assert!(supports_silent(&e));
        let spec = build_command(&e, true).unwrap();
        assert_eq!(spec.exe, OsString::from("msiexec.exe"));
        let args: Vec<String> = spec.args.iter().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(args, vec!["/x", "{11111111-2222-3333-4444-555555555555}", "/qn", "/norestart"]);
        let normal = build_command(&e, false).unwrap();
        assert_eq!(normal.display, "msiexec.exe /x {11111111-2222-3333-4444-555555555555}");
    }

    #[test]
    fn quiet_string_has_priority() {
        let e = sample(
            "\"C:\\Program Files\\App\\uninst.exe\"",
            Some("\"C:\\Program Files\\App\\uninst.exe\" /S"),
            false,
        );
        assert!(supports_silent(&e));
        let spec = build_command(&e, true).unwrap();
        assert_eq!(spec.exe, OsString::from("C:\\Program Files\\App\\uninst.exe"));
        assert_eq!(spec.args, vec![OsString::from("/S")]);
        assert_eq!(spec.display, "\"C:\\Program Files\\App\\uninst.exe\" /S");
    }

    #[test]
    fn missing_uninstaller_is_detected() {
        let e = sample("C:\\NoExiste\\App\\uninst.exe", None, false);
        let spec = build_command(&e, false).unwrap();
        assert!(uninstaller_missing(&e, &spec));
        let msi = sample("MsiExec.exe /I{11111111-2222-3333-4444-555555555555}", None, true);
        let spec = build_command(&msi, false).unwrap();
        assert!(!uninstaller_missing(&msi, &spec));
    }

    #[test]
    fn entry_id_is_parsed() {
        let parts = entry_key_parts("HKLM\\32\\AppX").unwrap();
        assert_eq!(parts.1, 32);
        assert_eq!(parts.2, "AppX");
        assert!(entry_key_parts("NOPE\\64\\algo").is_none());
        assert!(entry_key_parts("HKLM\\64\\").is_none());
    }

    #[test]
    fn missing_entry_key_is_not_found() {
        assert!(!entry_key_exists("HKLM\\64\\{00000000-0000-0000-0000-000000000000}"));
        assert!(!entry_key_exists(""));
        assert!(!entry_key_exists("NOPE\\64\\algo"));
    }

    #[test]
    fn unknown_process_is_not_an_uninstaller() {
        assert!(!uninstaller_active("no-existe-xyz.exe"));
        assert!(process_names().iter().any(|n| n.ends_with(".exe")));
    }

    #[test]
    fn detects_self_by_install_dir() {
        let mut e = sample("C:\\Program Files\\UnRUSTaller\\uninstall.exe", None, false);
        e.install_location = None;
        assert!(!is_self(&e));
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_string_lossy()
            .to_string();
        e.install_location = Some(dir.clone());
        assert!(is_self(&e));
        e.install_location = None;
        e.uninstall_string = Some(format!("\"{}\\\\uninstall.exe\"", dir));
        assert!(is_self(&e));
    }

    #[test]
    fn exe_without_quiet_is_not_silent() {
        let e = sample("C:\\App\\uninst.exe /uninstall", None, false);
        assert!(!supports_silent(&e));
        assert!(build_command(&e, true).is_err());
        let normal = build_command(&e, false).unwrap();
        assert_eq!(normal.exe, OsString::from("C:\\App\\uninst.exe"));
        assert_eq!(normal.args, vec![OsString::from("/uninstall")]);
    }
}
