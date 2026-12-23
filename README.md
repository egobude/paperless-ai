# Paperless-AI App (Windows, Linux & Android)

Eine schnelle, native und GPU-gerenderte Client-App auf Basis von [Rune](https://github.com/anomalyco/rune) für **Windows Desktop, Linux Desktop und Android**, speziell für **Paperless-AI Standalone** (ohne Paperless-ngx).

Mit der App kannst du Dokumente, Rechnungen, Scans und Fotos direkt vom PC oder Smartphone an Paperless-AI senden, automatisch per KI analysieren lassen und dein gesamtes Dokumentenarchiv komfortabel durchsuchen, ansehen und bearbeiten.

---

## Highlights & Funktionen

### Dokumente senden (Upload & KI-Verarbeitung)
- **Desktop Drag & Drop:** PDFs, Bilder, Scans und Office-Dokumente direkt aus dem Windows-Explorer oder Linux-Dateimanager ins Fenster ziehen.
- **Native Datei- & Foto-Picker:** Unterstützung für den nativen System-Dateidialog (`Ctrl+O`), Android Storage Access Framework und Android Photo Picker.
- **Android „Teilen mit Paperless-AI“:** PDFs, Fotos oder Text-Notizen direkt aus WhatsApp, Gmail, Browser oder Scanner-Apps über das Android-Teilen-Menü (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`) an die App übergeben.
- **Schnell-Vorlagen (1-Klick-Presets):** *Rechnung*, *Steuer*, *Garantie* und *Vertrag* setzen mit einem Klick passende Tags und KI-Prompts.
- **Optionale Metadaten & KI-Steuerung:** Titel, Tags, Korrespondent, zusätzlicher KI-Hinweis (Prompt), Umschalter für sofortige KI-Analyse sowie Hintergrund-Queue (`background=true`).
- **System-Benachrichtigungen:** Native Abschluss-Benachrichtigungen nach dem Upload via `rune-notify`.

### Dokumenten-Übersicht & Viewer
- **Volltext- & Filter-Suche:** Durchsuche dein Paperless-AI-Archiv nach Titel, OCR-Volltext oder Suchsyntax (z. B. `tag:Steuer`), sortierbar nach *Neueste*, *Datum* und *Titel*.
- **1-Klick-Tag-Filter-Chips:** Farbige Tag-Pills direkt unter der Suche für sofortiges Filtern.
- **Desktop Master-Detail & Mobile Viewer:**
  - Auf **Windows/Linux (`≥ 760 pt`)**: Unabhängig scrollbare Dokumentliste mit Vorschaubildern links und großer Detail-Ansicht rechts.
  - Auf **Android (`< 760 pt`)**: Ergonomische Bottom-Navigation-Bar in Daumenreichweite mit flüssigem Wechsel zwischen Liste und Vollbild-Detailansicht.
- **Vorschau, OCR & Datei-Aktionen:**
  - Gerenderte Dokument-Thumbnails direkt aus Paperless-AI (`/api/documents/:id/thumb`).
  - **Öffnen:** Lädt die PDF-/Originaldatei und öffnet sie im System-Viewer (Windows/Linux/Android).
  - **Speichern:** Nativer *Speichern unter…*-Dialog.
  - **Web-UI:** Öffnet das Dokument direkt im Browser in Paperless-AI.
  - **Erkannter Text (OCR):** Vollständige Textvorschau mit 1-Klick-Button **„Kopieren“** (ideal für IBANs, Rechnungsnummern oder Beträge).
- **Inline-Metadaten bearbeiten:** Titel, Korrespondent, Dokumenttyp, Erstellungsdatum und Tags direkt in der App anpassen und per `PATCH /api/documents/:id` speichern.

### Einheitliches Design & Plattform-Integration
- **Einheitliches Icon-System:** Eigenes App-Icon für Windows/Linux (`assets/paperless-ai.png`), Android-Launcher-Icons (`res/mipmap-*`) und über 20 gestochen scharfe Vektor-Icons (`src/icons.rs`).
- **Adaptives Theming:** System-, Hell- und Dunkelmodus sowie 6 wählbare Akzentfarben.
- **Sichere Zugangsdaten:** API-Key (`x-api-key`) wird im System-Keystore gespeichert (Windows Credential Manager, AndroidKeyStore, Linux Secret Service).
- **Auto-Verbindung & Onboarding:** Automatische Verbindungsprüfung beim Start und geführte Einrichtung bei Erststart.

---

## Schnellstart & Einrichtung

1. **App installieren:** Lade das passende Paket aus den [GitHub Releases](../../releases) herunter:
   - **Windows:** `paperless-ai-windows-x86_64.zip` entpacken und `paperless-ai.exe` starten.
   - **Linux:** `.deb`-Paket installieren oder `.tar.gz` entpacken.
   - **Android:** `paperless-ai-arm64-v8a.apk` auf dem Smartphone installieren.
2. **Server verbinden:**
   - Öffne in der App **Einstellungen** (`Ctrl+,`).
   - Trage deine **Paperless-AI Standalone-URL** ein (z. B. `http://192.168.178.67:30226` oder `https://paperless.deine-domain.de`).
   - Erzeuge in Paperless-AI unter *Einstellungen → API-Keys* einen API-Key und füge ihn in der App ein.
   - Klicke auf **Verbindung testen** — danach sind Upload und Dokumenten-Übersicht sofort einsatzbereit.

---

## Tastenkürzel (Desktop)

| Shortcut | Aktion |
| --- | --- |
| `Ctrl+O` | Dokumente zum Hochladen auswählen |
| `Ctrl+D` | Dokumenten-Übersicht öffnen |
| `Ctrl+R` | Dokumentenliste aktualisieren |
| `Ctrl+,` | Einstellungen öffnen |
| `Ctrl+M` | Fenster minimieren |
| `F11` | Vollbild umschalten |
| `Ctrl+Q` | App beenden |

---

## Verwendete Paperless-AI Standalone API

Die App kommuniziert direkt per pure-Rust HTTP/TLS (`ureq` + `rustls`/`ring`, ohne OpenSSL-Abhängigkeit) mit Paperless-AI v4+ (Standalone):

| Endpunkt | Verwendung |
| --- | --- |
| `GET /health` & `GET /api/session` | Erreichbarkeit, Version & API-Key-Prüfung |
| `POST /api/documents/upload` | Dokument-Upload (`multipart/form-data`, `x-api-key`, `Idempotency-Key`) |
| `GET /api/metadata` | Tags (inkl. Farben), Korrespondenten & Dokumenttypen |
| `GET /api/documents` | Paginierte Suche, Filterung & Sortierung |
| `GET /api/documents/:id` | Dokument-Details & extrahierter OCR-Text |
| `PATCH /api/documents/:id` | Inline-Bearbeitung von Titel, Datum, Korrespondent, Typ & Tags |
| `GET /api/documents/:id/thumb` | Vorschaubild (Thumbnail) |
| `GET /api/documents/:id/file` | Download der archivierten PDF- bzw. Originaldatei |

---

## Lokal bauen & testen

### Voraussetzungen
- Aktuelle Rust-Toolchain (`rustup` / `cargo`)
- Optional für Packaging & Android: `rune-cli` (gepinnt auf die in `Cargo.toml` verwendete Revision) sowie Android SDK/NDK + JDK 21 + `kotlinc`

### Befehle

```sh
# Desktop-App starten
cargo run

# Unit-, Mock-Server- und UI-Tests ausführen
cargo test

# Linting (streng, wie in CI)
cargo clippy --all-targets -- -D warnings

# Headless UI-Snapshots rendern
cargo run -- --snap desktop-send.png --scene send-ready
cargo run -- --snap desktop-docs.png --scene docs-dark
cargo run -- --snap mobile-docs.png --size 412x820 --scene docs-list

# Android APK (arm64-v8a) bauen
rune android build --release --abi arm64-v8a --out-dir dist/android
```

---

## CI/CD & Releases (GitHub Actions)

Der Workflow [.github/workflows/ci.yml](.github/workflows/ci.yml) prüft jeden Push und Pull Request und erzeugt plattformspezifische Artefakte:

- **`paperless-ai-windows-desktop-x86_64`** — Windows Desktop `.zip` (`paperless-ai.exe`)
- **`paperless-ai-linux-desktop-x86_64`** — Linux Desktop `.deb` & `.tar.gz`
- **`paperless-ai-android-arm64`** — Android `.apk` (`arm64-v8a`)
- **`paperless-ai-ui-snapshots`** — Headless Desktop- & Mobile-Screenshots

Bei jedem gepushten Versionstag (`v*`, z. B. `v0.1.0`) veröffentlicht der Workflow automatisch alle Build-Artefakte im zugehörigen GitHub Release.

*(Optional: Für signierte Android-Release-Updates können die GitHub-Secrets `RUNE_ANDROID_KEYSTORE_B64`, `RUNE_ANDROID_STORE_PASS`, `RUNE_ANDROID_KEY_ALIAS` und `RUNE_ANDROID_KEY_PASS` hinterlegt werden.)*
