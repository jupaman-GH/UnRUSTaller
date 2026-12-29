use std::io::Cursor;
use std::path::Path;
use std::ptr;

use base64::Engine;
use winapi::shared::windef::{HBITMAP, HICON};
use winapi::um::shellapi::ExtractIconExW;
use winapi::um::wingdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use winapi::um::winuser::{
    DestroyIcon, GetDC, GetIconInfo, LoadImageW, ReleaseDC, ICONINFO, IMAGE_ICON, LR_LOADFROMFILE,
};

// PrivateExtractIconsW no esta declarada en winapi: se enlaza a mano.
#[link(name = "user32")]
extern "system" {
    fn PrivateExtractIconsW(
        file_name: *const u16,
        icon_index: i32,
        cx_icon: i32,
        cy_icon: i32,
        hicon: *mut HICON,
        icon_id: *mut u32,
        icons: u32,
        flags: u32,
    ) -> u32;
}

use crate::model::AppEntry;

/// Lado del PNG que se entrega a la interfaz.
const TARGET: i32 = 96;

/// Devuelve un data URL PNG con el icono de la app, o None si no se encuentra.
pub fn resolve_data_url(entry: &AppEntry) -> Option<String> {
    let png = icon_png(entry)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Some(format!("data:image/png;base64,{}", b64))
}

fn icon_png(entry: &AppEntry) -> Option<Vec<u8>> {
    // 1. DisplayIcon es la fuente mas fiable: "ruta.exe,0", "ruta.ico", etc.
    if let Some(raw) = &entry.display_icon {
        if let Some((path, index)) = parse_icon_ref(raw) {
            if Path::new(&path).is_file() {
                if let Some(png) = extract_icon_png(&path, index) {
                    return Some(png);
                }
            }
        }
    }

    // 2. El ejecutable del desinstalador suele estar en la misma carpeta.
    if let Some(raw) = &entry.uninstall_string {
        if let Some(path) = parse_exe_ref(raw) {
            if Path::new(&path).is_file() {
                if let Some(png) = extract_icon_png(&path, 0) {
                    return Some(png);
                }
            }
        }
    }

    // 3. Primer .exe de la carpeta de instalacion.
    if let Some(dir) = &entry.install_location {
        let dir = dir.trim().trim_matches('"');
        if let Some(path) = find_exe_in_dir(dir, &entry.name) {
            if let Some(png) = extract_icon_png(&path, 0) {
                return Some(png);
            }
        }
    }

    None
}

/// Separa "C:\ruta\app.exe,0" en (ruta, indice). Ignora recursos de Windows.
fn parse_icon_ref(raw: &str) -> Option<(String, i32)> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with('@') || raw.to_lowercase().contains("msiexec") {
        return None;
    }

    if let Some(rest) = raw.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = &rest[..end];
        let after = rest[end + 1..].trim().trim_start_matches(',');
        let index = after
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);
        return Some((path.to_string(), index));
    }

    // Sin comillas: busca una coma final seguida de un numero.
    if let Some((path, idx)) = raw.rsplit_once(',') {
        let idx = idx.trim();
        if let Ok(index) = idx.parse::<i32>() {
            let lower = path.to_lowercase();
            if lower.ends_with(".exe") || lower.ends_with(".ico") || lower.ends_with(".dll") {
                return Some((path.trim().to_string(), index));
            }
        }
    }

    Some((raw.to_string(), 0))
}

/// Extrae la ruta del .exe de un comando de desinstalacion.
fn parse_exe_ref(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.to_lowercase().contains("msiexec") {
        return None;
    }
    if let Some(rest) = raw.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = &rest[..end];
        if path.to_lowercase().ends_with(".exe") {
            return Some(path.to_string());
        }
        return None;
    }
    let lower = raw.to_lowercase();
    let pos = lower.find(".exe")?;
    Some(raw[..pos + 4].to_string())
}

/// Busca un .exe dentro de una carpeta, prefiriendo uno que se parezca al nombre.
fn find_exe_in_dir(dir: &str, app_name: &str) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut exes: Vec<String> = Vec::new();
    for item in entries.flatten().take(200) {
        let path = item.path();
        if path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            if let Some(s) = path.to_str() {
                exes.push(s.to_string());
            }
        }
    }
    if exes.is_empty() {
        return None;
    }
    let first_word = app_name
        .split(|c: char| !c.is_alphanumeric())
        .find(|w| w.len() >= 3)
        .unwrap_or("")
        .to_lowercase();
    if first_word.len() >= 3 {
        if let Some(hit) = exes.iter().find(|p| {
            Path::new(p)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase().starts_with(&first_word))
                .unwrap_or(false)
        }) {
            return Some(hit.clone());
        }
    }
    if exes.len() == 1 {
        return Some(exes.remove(0));
    }
    exes.sort_by_key(|p| p.len());
    exes.into_iter().next()
}

fn to_wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Extrae un icono (a tamano TARGET si es posible) y lo convierte a PNG.
fn extract_icon_png(path: &str, index: i32) -> Option<Vec<u8>> {
    let wide = to_wide(path);
    let is_ico = Path::new(path)
        .extension()
        .map(|e| e.eq_ignore_ascii_case("ico"))
        .unwrap_or(false);

    unsafe {
        let mut hicon: HICON = ptr::null_mut();
        if is_ico {
            hicon = LoadImageW(
                ptr::null_mut(),
                wide.as_ptr(),
                IMAGE_ICON,
                TARGET,
                TARGET,
                LR_LOADFROMFILE,
            ) as HICON;
        } else {
            // PrivateExtractIconsW permite pedir el tamano exacto (iconos grandes).
            let extracted = PrivateExtractIconsW(
                wide.as_ptr(),
                index.max(0),
                TARGET,
                TARGET,
                &mut hicon,
                ptr::null_mut(),
                1,
                0,
            );
            if extracted == 0 || hicon.is_null() {
                let mut temp: HICON = ptr::null_mut();
                let count = ExtractIconExW(wide.as_ptr(), index, &mut temp, ptr::null_mut(), 1);
                if count > 0 {
                    hicon = temp;
                }
            }
        }

        if hicon.is_null() {
            return None;
        }

        let png = hicon_to_png(hicon);
        DestroyIcon(hicon);
        png
    }
}

unsafe fn hicon_to_png(hicon: HICON) -> Option<Vec<u8>> {
    let mut info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut info) == 0 {
        return None;
    }

    let result = if info.hbmColor.is_null() {
        None
    } else {
        hbitmap_to_png(info.hbmColor, info.hbmMask)
    };

    if !info.hbmColor.is_null() {
        DeleteObject(info.hbmColor as *mut _);
    }
    if !info.hbmMask.is_null() {
        DeleteObject(info.hbmMask as *mut _);
    }
    result
}

unsafe fn hbitmap_to_png(hbm: HBITMAP, hbm_mask: HBITMAP) -> Option<Vec<u8>> {
    let mut bmp: BITMAP = std::mem::zeroed();
    let got = GetObjectW(
        hbm as *mut _,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bmp as *mut _ as *mut _,
    );
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        return None;
    }
    let (w, h) = (bmp.bmWidth, bmp.bmHeight);
    if w > 512 || h > 512 {
        return None;
    }

    let screen_dc = GetDC(ptr::null_mut());
    let dc = CreateCompatibleDC(screen_dc);

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h; // de arriba hacia abajo
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut buf = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(
        dc,
        hbm,
        0,
        h as u32,
        buf.as_mut_ptr() as *mut _,
        &mut bmi,
        DIB_RGB_COLORS,
    );

    // La mascara sirve para recuperar la transparencia de iconos sin canal alfa.
    let mut mask_buf = Vec::new();
    if lines != 0 && !hbm_mask.is_null() {
        let mut mbmi = bmi;
        mbmi.bmiHeader.biBitCount = 32;
        let mut mbuf = vec![0u8; (w * h * 4) as usize];
        let mlines = GetDIBits(
            dc,
            hbm_mask,
            0,
            h as u32,
            mbuf.as_mut_ptr() as *mut _,
            &mut mbmi,
            DIB_RGB_COLORS,
        );
        if mlines != 0 {
            mask_buf = mbuf;
        }
    }

    DeleteDC(dc);
    ReleaseDC(ptr::null_mut(), screen_dc);

    if lines == 0 {
        return None;
    }

    // BGRA -> RGBA
    let mut has_alpha = false;
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
        if px[3] != 0 {
            has_alpha = true;
        }
    }
    if !has_alpha {
        for (i, px) in buf.chunks_exact_mut(4).enumerate() {
            // Si la mascara esta en blanco, el pixel es transparente.
            let masked = mask_buf
                .get(i * 4..i * 4 + 4)
                .map(|m| m[0] != 0 || m[1] != 0 || m[2] != 0)
                .unwrap_or(false);
            px[3] = if masked { 0 } else { 255 };
        }
    }

    let rgba = image::RgbaImage::from_raw(w as u32, h as u32, buf)?;
    let rgba = if w != TARGET || h != TARGET {
        image::imageops::resize(&rgba, TARGET as u32, TARGET as u32, image::imageops::FilterType::Lanczos3)
    } else {
        rgba
    };

    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}
