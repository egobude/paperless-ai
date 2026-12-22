# Paperless-AI Mobile (Rune Android + Desktop)

Eine mobile-first App mit [Rune](https://github.com/anomalyco/rune) für **Android & Desktop**, um Dokumente (PDFs, Scans, Fotos) direkt an eine **Paperless-AI Standalone**-Instanz (`POST /api/documents/upload`) zu senden und automatisch per KI verarbeiten zu lassen.

## Features

- **Dokument- & Foto-Auswahl:**
  - **Dokumente** (`Tx::pick_files` / Android Storage Access Framework) für PDFs, Scans, Office & Text
  - **Fotos / Galerie** (`Tx::pick_photos` / Android Photo Picker) für abfotografierte Belege
- **Paperless-AI Standalone API (`src/api.rs`):**
  - Direkter `multipart/form-data`-Upload an `POST /api/documents/upload` mit `x-api-key` & `Idempotency-Key`
  - Verbindungstest über `GET /health` + `GET /api/session`
  - Optionale Metadaten: Titel, Tags, Korrespondent, Bibliothek, eigener KI-Hinweis (`prompt`), KI-Analyse-Schalter (`skipAnalysis`) und Hintergrund-Queue (`background=true`)
- **Sicher & mobilgerecht:**
  - API-Key im System-Keystore (`Credentials::system()` → AndroidKeyStore AES-256-GCM auf Android)
  - Edge-to-Edge Safe-Area & Soft-Keyboard-Insets (`Cx::safe_area()`, `Cx::keyboard_inset()`), Back-to-Escape
  - Native Upload-Benachrichtigungen via `rune-notify`
  - Hell/Dunkel/System-Design + 6 Akzentfarben

## Auf Desktop starten & testen

```sh
cargo run
# oder im Entwicklungsmodus:
rune dev
```

Tests & Headless-Snapshots:

```sh
cargo test
cargo run -- --snap preview-send.png --scene send-ready
cargo run -- --snap preview-settings.png --scene settings-light
```

## Als Android-APK bauen

Voraussetzungen für den Android-Build (siehe `rune doctor` / Rune `ANDROID.md`):
- Rust Android-Target: `rustup target add aarch64-linux-android` (für echte Geräte) bzw. `x86_64-linux-android` (Emulator)
- Android SDK (`ANDROID_HOME`), Android NDK (`ANDROID_NDK_LATEST_HOME`), JDK (`keytool`) und `kotlinc`

Danach reicht ein einziger Befehl mit `rune-cli`:

```sh
rune android build --abi arm64-v8a
# oder direkt auf ein angeschlossenes Gerät/Emulator:
rune android run --abi arm64-v8a
```
