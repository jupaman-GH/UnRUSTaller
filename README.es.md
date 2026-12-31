# UnRUSTaller

[English](README.md) | **Español**

Reemplazo gratuito y rápido de la sección «Desinstalar un programa» de Windows. Hecho en Rust con Tauri 2, con interfaz propia transparente y en 3D.

## Capturas

Ventana principal: lista de aplicaciones, filtros y datos de la aplicación seleccionada.

![Ventana principal de UnRUSTaller](Pics/Main.png)

Espacio en disco usado por aplicación.

![Espacio en disco usado por aplicación](Pics/Disk.png)

## Características

- Lista las aplicaciones instaladas al instante (caché en disco + lectura del registro).
- Desinstalación normal o silenciosa, con elevación (UAC) cuando hace falta.
- Punto de restauración opcional antes de desinstalar.
- Verificación del resultado: espera al desinstalador, comprueba la clave de registro y avisa si quedó incompleta.
- Detecta restos (carpetas y accesos directos) y los mueve a la papelera.
- Cola de desinstalación: marca varias apps y desinstálalas una por una. Se puede cancelar la desinstalación en curso y detener la cola.
- Historial de desinstalaciones.
- Tamaño real en disco y fecha de último uso.
- Búsqueda, filtros por tipo, editor, fecha y tamaño; orden por columnas.
- Apariencia ajustable: tema claro/oscuro/sistema, acrílico, mica, difuso o sólido, color de acento y de fondo, intensidades.
- Copiar datos de una app con clic derecho.
- Actualización automática desde las versiones publicadas en GitHub.
- Se desinstala a sí misma como cualquier otra app (botón Desinstalar en su ficha).

## Descarga

Instalador más reciente: [Releases](https://github.com/jupaman-GH/UnRUSTaller/releases/latest).

Archivo: `UnRUSTaller_<versión>_x64-setup.exe`.

La instalación es por usuario (no pide administrador) y va a `%LOCALAPPDATA%\UnRUSTaller`.

## Actualizaciones

La app consulta la última versión publicada en GitHub al abrirse. Si hay una nueva, aparece un botón «Actualizar a vX.Y.Z» en la barra de título. También se puede buscar a mano en Ajustes («Buscar actualización»).

El botón descarga el instalador de la release, cierra la app y lo ejecuta.

## Compilar

Requisitos: Rust, Node.js y los requisitos de Tauri 2 para Windows (WebView2 y Visual Studio Build Tools).

```bash
npm install
npx tauri build
```

Los instaladores quedan en:

- `src-tauri/target/release/bundle/nsis/UnRUSTaller_<versión>_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/UnRUSTaller_<versión>_x64_en-US.msi`

Pruebas del backend:

```bash
cd src-tauri
cargo test --release --lib
```

## Publicar una versión nueva

1. Cambia la versión en `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `package.json` y `package-lock.json`.
2. Compila con `npx tauri build`.
3. Crea la release y sube el instalador NSIS:

```bash
gh release create v1.0.10 "src-tauri/target/release/bundle/nsis/UnRUSTaller_1.0.10_x64-setup.exe" --title "UnRUSTaller 1.0.10" --notes "Cambios de la versión"
```

La app detecta la release nueva y ofrece actualizar.

## Estructura

- `src/`: interfaz (HTML, CSS y JavaScript sin frameworks).
- `src-tauri/src/`: backend en Rust (registro, desinstalación, cola, restos, historial, iconos, actualización).
- `src-tauri/`: configuración de Tauri e instaladores.

## Licencia

Uso libre. Sin garantía.

## Donaciones

Estoy desarrollando varios programas más que intentan facilitar el día a día de todos. Todo el software en desarrollo será gratuito. Donar es la verdadera forma de que cada moneda que recibe el desarrollador sea porque realmente se la merece, de forma voluntaria. ¡GRACIAS!

[![ko-fi](https://raw.githubusercontent.com/jupaman-GH/Univert/main/Assets/logomarkLogo.Png)](https://ko-fi.com/friezasama) BUY ME A COFFEE
