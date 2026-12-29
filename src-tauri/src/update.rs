use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;
use winapi::um::shellapi::ShellExecuteW;

const REPO: &str = "jupaman-GH/UnRUSTaller";
const RELEASES_URL: &str = "https://github.com/jupaman-GH/UnRUSTaller/releases";

/// Datos de la ultima version publicada en GitHub.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    pub notes: String,
    pub published_at: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

/// Compara dos versiones numericas (1.2.3). Devuelve true si latest > current.
pub fn newer(latest: &str, current: &str) -> bool {
    let a = version_parts(latest);
    let b = version_parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn fetch_latest() -> Result<serde_json::Value, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", REPO);
    let result = ureq::get(&url)
        .timeout(Duration::from_secs(15))
        .set("User-Agent", "UnRUSTaller")
        .set("Accept", "application/vnd.github+json")
        .call();
    match result {
        Ok(resp) => resp
            .into_json::<serde_json::Value>()
            .map_err(|e| format!("GitHub devolvió una respuesta no válida: {}", e)),
        Err(ureq::Error::Status(404, _)) => Err("Todavía no hay versiones publicadas en GitHub.".into()),
        Err(e) => Err(format!("No se pudo consultar GitHub: {}", e)),
    }
}

/// Consulta la ultima version publicada en GitHub y la compara con la actual.
pub fn check() -> Result<UpdateInfo, String> {
    let json = fetch_latest()?;
    let tag = json["tag_name"].as_str().unwrap_or("").to_string();
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    if latest.is_empty() {
        return Err("GitHub no devolvió ninguna versión publicada.".into());
    }
    let current = env!("CARGO_PKG_VERSION").to_string();
    let assets = json["assets"].as_array().cloned().unwrap_or_default();
    let lower = |a: &serde_json::Value| a["name"].as_str().map(|n| n.to_lowercase()).unwrap_or_default();
    let pick = assets
        .iter()
        .find(|a| lower(a).ends_with("-setup.exe"))
        .or_else(|| assets.iter().find(|a| lower(a).ends_with(".exe")))
        .or_else(|| assets.iter().find(|a| lower(a).ends_with(".msi")));
    let asset_name = pick.and_then(|a| a["name"].as_str().map(|s| s.to_string()));
    let asset_url = pick.and_then(|a| a["browser_download_url"].as_str().map(|s| s.to_string()));
    let asset_size = pick.and_then(|a| a["size"].as_u64());

    Ok(UpdateInfo {
        has_update: newer(&latest, &current),
        current,
        latest,
        notes: json["body"].as_str().unwrap_or("").to_string(),
        published_at: json["published_at"].as_str().unwrap_or("").to_string(),
        asset_name,
        asset_url,
        asset_size,
    })
}

/// Abre un archivo con los argumentos indicados usando ShellExecuteW.
fn shell_open(file: &str, params: &str) -> Result<(), String> {
    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let file_w: Vec<u16> = OsStr::new(file).encode_wide().chain(std::iter::once(0)).collect();
    let params_w: Vec<u16> = OsStr::new(params).encode_wide().chain(std::iter::once(0)).collect();
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file_w.as_ptr(),
            params_w.as_ptr(),
            std::ptr::null(),
            1,
        )
    };
    if r as isize <= 32 {
        return Err("No se pudo iniciar la instalación.".into());
    }
    Ok(())
}

/// Abre la pagina de versiones del repositorio en el navegador.
pub fn open_release_page() -> Result<(), String> {
    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let url: Vec<u16> = OsStr::new(RELEASES_URL).encode_wide().chain(std::iter::once(0)).collect();
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if r as isize <= 32 {
        return Err("No se pudo abrir el navegador.".into());
    }
    Ok(())
}

/// Descarga el instalador de la ultima version y lo lanza tras cerrar la app.
/// Devuelve la version que se va a instalar.
pub fn install(app: &AppHandle) -> Result<String, String> {
    let info = check()?;
    if !info.has_update {
        return Err("Ya tienes la última versión instalada.".into());
    }
    let url = info
        .asset_url
        .clone()
        .ok_or_else(|| "La última versión no tiene instalador publicado.".to_string())?;
    let name = info
        .asset_name
        .clone()
        .unwrap_or_else(|| "UnRUSTaller_instalador.exe".to_string());

    let dir = std::env::temp_dir().join("UnRUSTaller_update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la descarga: {}", e))?;
    let path = dir.join(&name);

    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(300))
        .set("User-Agent", "UnRUSTaller")
        .call()
        .map_err(|e| format!("No se pudo descargar la actualización: {}", e))?;
    let mut reader = resp.into_reader();
    let mut file =
        std::fs::File::create(&path).map_err(|e| format!("No se pudo guardar la descarga: {}", e))?;
    std::io::copy(&mut reader, &mut file).map_err(|e| format!("La descarga se interrumpió: {}", e))?;
    drop(file);

    // Se lanza el instalador en modo actualizacion (/UPDATE): instala encima de
    // la version actual sin desinstalarla, conserva accesos directos y datos, y
    // no muestra el asistente (/P = modo pasivo, solo barra de progreso). /R
    // vuelve a abrir la app al terminar. El propio instalador cierra la app si
    // sigue abierta.
    let exe_path = path.to_string_lossy().to_string();
    if exe_path.to_lowercase().ends_with(".msi") {
        let params = format!("/i \"{}\" /passive", exe_path);
        shell_open("msiexec.exe", &params)?;
    } else {
        shell_open(&exe_path, "/P /UPDATE /R")?;
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        handle.exit(0);
    });
    Ok(info.latest)
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn compares_versions() {
        assert!(newer("1.0.1", "1.0.0"));
        assert!(newer("v1.2", "1.1.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("1.0.0", "1.0.1"));
        assert!(!newer("", "1.0.0"));
        assert!(newer("2.0.0", "1.9.9"));
    }
}
