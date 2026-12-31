# UnRUSTaller

**English** | [Español](README.es.md)

A free and fast replacement for the Windows "Uninstall a program" section. Built in Rust with Tauri 2, with its own transparent 3D interface.

## Screenshots

Main window: app list, filters and details of the selected app.

![UnRUSTaller main window](Pics/Main.png)

Disk usage by app.

![Disk usage by app](Pics/Disk.png)

## Features

- Lists installed apps instantly (disk cache + registry read).
- Normal or silent uninstall, with elevation (UAC) when needed.
- Optional restore point before uninstalling.
- Result check: waits for the uninstaller, checks the registry key and warns if the uninstall was incomplete.
- Finds leftovers (folders and shortcuts) and moves them to the Recycle Bin.
- Uninstall queue: check several apps and uninstall them one by one. You can cancel the running uninstall and stop the queue.
- Uninstall history.
- Real disk size and last used date.
- Search, filters by type, publisher, date and size; sort by columns.
- Adjustable look: light/dark/system theme, acrylic, mica, blur or solid, accent and background colors, intensities.
- Copy app data with right click.
- Automatic update from releases published on GitHub.
- Uninstalls itself like any other app (Uninstall button on its card).

## Download

Latest installer: [Releases](https://github.com/jupaman-GH/UnRUSTaller/releases/latest).

File: `UnRUSTaller_<version>_x64-setup.exe`.

The install is per user (no administrator prompt) and goes to `%LOCALAPPDATA%\UnRUSTaller`.

## Updates

The app checks the latest version published on GitHub when it opens. If a new version exists, an "Update to vX.Y.Z" button appears in the title bar. You can also check by hand in Settings ("Check for update").

The button downloads the installer from the release, closes the app and runs it.

## Build

Requirements: Rust, Node.js and the Tauri 2 requirements for Windows (WebView2 and Visual Studio Build Tools).

```bash
npm install
npx tauri build
```

Installers are saved in:

- `src-tauri/target/release/bundle/nsis/UnRUSTaller_<version>_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/UnRUSTaller_<version>_x64_en-US.msi`

Backend tests:

```bash
cd src-tauri
cargo test --release --lib
```

## Publish a new version

1. Change the version in `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `package.json` and `package-lock.json`.
2. Build with `npx tauri build`.
3. Create the release and upload the NSIS installer:

```bash
gh release create v1.0.10 "src-tauri/target/release/bundle/nsis/UnRUSTaller_1.0.10_x64-setup.exe" --title "UnRUSTaller 1.0.10" --notes "Release notes"
```

The app detects the new release and offers the update.

## Structure

- `src/`: interface (HTML, CSS and JavaScript, no frameworks).
- `src-tauri/src/`: Rust backend (registry, uninstall, queue, leftovers, history, icons, update).
- `src-tauri/`: Tauri configuration and installers.

## License

Free to use. No warranty.

## Donations

I am developing several more pieces of software that try to make everyone's daily life easier. Every software under development will be free. Donating is the real way for every coin the developer receives to be because they truly deserve it, given voluntarily. THANK YOU!

[![ko-fi](https://raw.githubusercontent.com/jupaman-GH/Univert/main/Assets/logomarkLogo.Png)](https://ko-fi.com/friezasama) BUY ME A COFFEE
