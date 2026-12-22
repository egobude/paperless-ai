# Paperless-AI (Windows/Linux Desktop & Android)

Eine native GPU-gerenderte App mit [Rune](https://github.com/anomalyco/rune) für **Windows Desktop, Linux Desktop und Android**, um Dokumente (PDFs, Scans, Fotos) direkt an eine **Paperless-AI Standalone**-Instanz (`POST /api/documents/upload`) zu senden.

## Features

- **Echtes Desktop-Layout (Windows & Linux, `≥ 760 pt`):**
  - 980×680 Desktop-Fenster mit eigener Titelleiste (Minimieren, Maximieren/Wiederherstellen, Schließen) und gespeicherter Fensterposition
  - Linke Seitenleiste (Verbindungsstatus, Navigation, Warteschlangen-Zähler, Shortcuts)
  - 2-Spalten-Arbeitsbereich mit **Drag & Drop direkt aus dem Windows Explorer / Dateimanager** + dauerhaft sichtbarem KI-Metadaten-Panel
  - Native Menüleiste & Shortcuts (`Ctrl+O`, `Ctrl+,`, `Ctrl+M`, `F11`, `Ctrl+Q`)
- **Mobiles Layout (Android):**
  - Responsives 1-Spalten-Tab-Layout mit Safe-Area- & Soft-Keyboard-Insets (`Cx::safe_area()`, `Cx::keyboard_inset()`)
  - Android Storage Access Framework (`Tx::pick_files`) & Photo Picker (`Tx::pick_photos`)
- **Paperless-AI Standalone API (`src/api.rs`):**
  - `POST /api/documents/upload` (`multipart/form-data`, `x-api-key`, `Idempotency-Key`)
  - Verbindungstest (`GET /health` + `GET /api/session`)
  - Sichere API-Key-Speicherung im System-Keystore (Windows Credential Manager, AndroidKeyStore, Linux Secret Service)

## Starten & Testen

```sh
cargo run
cargo test
cargo clippy --all-targets -- -D warnings
```

## Artefakte via GitHub Actions

Der Workflow [.github/workflows/ci.yml](.github/workflows/ci.yml) erstellt automatisch:
- **`paperless-ai-windows-desktop-x86_64`** (Windows Desktop `.zip` mit `paperless-ai.exe`)
- **`paperless-ai-linux-desktop-x86_64`** (Linux Desktop `.deb` & `.tar.gz`)
- **`paperless-ai-android-arm64`** (Android `.apk`)
- **`paperless-ai-ui-snapshots`** (Headless Desktop- & Mobile-Screenshots)
