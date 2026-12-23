# Paperless-AI App (Windows, Linux & Android)

A fast, native, GPU-rendered client built with [Rune](https://github.com/anomalyco/rune) for **Windows Desktop, Linux Desktop, and Android**, designed specifically for **Paperless-AI Standalone** (without Paperless-ngx).

Send documents, invoices, scans, and photos directly from your PC or phone to Paperless-AI, analyze them with AI, chat with your document archive, and browse, zoom, and edit your documents effortlessly.

---

## Highlights & Features

### Send Documents (Upload, Camera & AI Processing)
- **Desktop Drag & Drop:** Drag PDFs, images, scans, and office files directly from Windows Explorer or your Linux file manager into the window.
- **Native File & Photo Pickers:** Full support for the native OS file dialog (`Ctrl+O`), Android Storage Access Framework, and Android Photo Picker.
- **Multi-Page Ephemeral Camera Capture (Android):** Snap multiple document pages back-to-back directly with the Android camera straight into the upload queue. Captures live **in RAM only** — never saved to the phone's gallery, DCIM, or MediaStore — and temporary cache files are wiped immediately after ingest.
- **Android Share Target:** Share PDFs, photos, or text notes directly from WhatsApp, Gmail, browsers, or scanner apps via Android's Share sheet (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`).
- **1-Click Upload Presets:** *Invoice*, *Tax*, *Warranty*, and *Contract* presets prefill tags and AI prompts with a single click.
- **Optional Metadata & AI Controls:** Set title, tags, correspondent, custom AI prompt, toggle immediate AI analysis, and choose background processing (`background=true`).
- **System Notifications:** Native upload completion notifications powered by `rune-notify`.

### Document Overview, Lightbox & Viewer
- **Full-Text & Filter Search:** Search your Paperless-AI archive by title, OCR text, or filter syntax (e.g. `tag:Steuer`), sortable by *Newest*, *Date*, and *Title*.
- **1-Click Tag Filter Chips:** Colored tag pills right below the search bar for instant filtering.
- **Desktop Master-Detail & Mobile Navigation:**
  - **Windows/Linux (`≥ 760 pt`):** Independently scrollable document list with thumbnails on the left and a spacious detail pane on the right.
  - **Android (`< 760 pt`):** Thumb-friendly 4-tab bottom navigation bar with smooth switching between list and full-screen detail views.
- **Fullscreen Image Lightbox (Multi-Touch & Desktop):**
  - Tap or click any document preview or queued image/camera scan to view it fullscreen (raster image documents automatically upgrade to full resolution).
  - **Native Mobile Multi-Touch:** Smooth 2-finger pinch-to-zoom (100%–500%) anchored around the pinch midpoint, fluid 2D panning (X & Y) with 1 or 2 fingers, and double-tap zoom (`100% ↔ 250%`).
  - **Desktop Controls:** Mouse wheel / trackpad zoom, drag panning, double-click zoom, `Ctrl + / - / 0`, and `Esc` (resets zoom first, then closes).
- **Preview, OCR & File Actions:**
  - Rendered document thumbnails fetched directly from Paperless-AI (`/api/documents/:id/thumb`).
  - **Open:** Downloads the archived PDF/original file and opens it in the system viewer (Windows/Linux/Android).
  - **Save:** Native *Save As…* dialog.
  - **Web UI:** Opens the document directly in Paperless-AI in your browser.
  - **Extracted Text (OCR):** Full OCR text viewer with a 1-click **Copy** button (handy for IBANs, invoice numbers, and amounts).
- **Inline Metadata Editing:** Edit title, correspondent, document type, creation date, and tags directly inside the app and save via `PATCH /api/documents/:id`.

### Streaming AI Chat (Desktop & Android)
- **Whole-Archive RAG Chat:** Ask questions across your entire Paperless-AI archive (`POST /api/rag/chat`) with live Server-Sent Events (SSE) streaming and clickable `[n]` source citations that jump straight to the referenced document.
- **Single-Document Chat:** Start a focused AI conversation directly from any document detail view (`POST /api/chat/document/:id`).
- **Quick Starter Prompts:** Ready-to-use prompt chips for summaries, deadlines, amounts, and key facts (`Ctrl+K` on Desktop).

### Unified Design & Platform Integration
- **Cohesive Icon System:** Custom app icon for Windows/Linux (`assets/paperless-ai.png`), Android launcher icons (`res/mipmap-*`), and 20+ crisp vector SVG icons (`src/icons.rs`).
- **Adaptive Theming:** System, Light, and Dark modes with 6 selectable accent colors.
- **Secure Credential Storage:** API key (`x-api-key`) is stored in the OS keystore (Windows Credential Manager, AndroidKeyStore, Linux Secret Service).
- **Startup Auto-Connect & Onboarding:** Automatic server connectivity check on launch with guided first-run setup.

---

## Quick Start & Setup

1. **Install the App:** Download the package for your platform from [GitHub Releases](../../releases):
   - **Windows:** Extract `paperless-ai-windows-x86_64.zip` and run `paperless-ai.exe`.
   - **Linux:** Install the `.deb` package or extract the `.tar.gz` archive.
   - **Android:** Install `paperless-ai-arm64-v8a.apk` on your phone.
2. **Connect Your Server:**
   - Open **Settings** (`Ctrl+,`) in the app.
   - Enter your **Paperless-AI Standalone URL** (e.g. `http://192.168.178.67:30226` or `https://paperless.your-domain.com`).
   - Create an API key in Paperless-AI under *Settings → API Keys* and paste it into the app.
   - Click **Test Connection** — upload, document browsing, and AI chat are ready immediately.

---

## Keyboard Shortcuts (Desktop)

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` | Select documents to upload |
| `Ctrl+D` | Open Documents tab |
| `Ctrl+K` | Open AI Chat tab |
| `Ctrl+R` | Refresh document list |
| `Ctrl+,` | Open Settings |
| `Ctrl+M` | Minimize window |
| `F11` | Toggle fullscreen |
| `Ctrl+Q` | Quit app |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset in Lightbox |
| `Esc` | Reset Lightbox zoom / close Lightbox |

---

## Paperless-AI Standalone API Endpoints

The app talks directly to Paperless-AI v4+ (Standalone) using pure-Rust HTTP/TLS (`ureq` + `rustls`/`ring`, no OpenSSL dependency):

| Endpoint | Purpose |
| --- | --- |
| `GET /health` & `GET /api/session` | Server reachability, version & API key verification |
| `POST /api/documents/upload` | Document upload (`multipart/form-data`, `x-api-key`, `Idempotency-Key`) |
| `GET /api/metadata` | Tags (with colors), correspondents & document types |
| `GET /api/documents` | Paginated search, filtering & sorting |
| `GET /api/documents/:id` | Document details & extracted OCR text |
| `PATCH /api/documents/:id` | Inline editing of title, date, correspondent, type & tags |
| `GET /api/documents/:id/thumb` | Document thumbnail preview |
| `GET /api/documents/:id/file` | Download archived PDF or original file |
| `POST /api/rag/chat` | Streaming RAG chat across the entire archive (SSE) |
| `POST /api/chat/document/:id` | Streaming AI chat scoped to a single document (SSE) |

---

## Building & Testing Locally

### Prerequisites
- Recent Rust toolchain (`rustup` / `cargo`)
- Optional for packaging & Android: `rune-cli` (pinned to the revision in `Cargo.toml`) plus Android SDK/NDK, JDK 21, and `kotlinc`

### Commands

```sh
# Run the desktop app
cargo run

# Run unit, mock-server, and UI tests
cargo test

# Strict linting (matches CI)
cargo clippy --all-targets -- -D warnings

# Render headless UI snapshots
cargo run -- --snap desktop-send.png --scene send-ready
cargo run -- --snap desktop-docs.png --scene docs-dark
cargo run -- --snap desktop-chat.png --scene chat-dark
cargo run -- --snap mobile-docs.png --size 412x820 --scene docs-list

# Build Android APK (arm64-v8a)
rune android build --release --abi arm64-v8a --out-dir dist/android
```

---

## CI/CD & Releases (GitHub Actions)

The workflow [.github/workflows/ci.yml](.github/workflows/ci.yml) validates every push and pull request and builds platform-specific artifacts:

- **`paperless-ai-windows-desktop-x86_64`** — Windows Desktop `.zip` (`paperless-ai.exe`)
- **`paperless-ai-linux-desktop-x86_64`** — Linux Desktop `.deb` & `.tar.gz`
- **`paperless-ai-android-arm64`** — Android `.apk` (`arm64-v8a`)
- **`paperless-ai-ui-snapshots`** — Headless Desktop & Mobile UI screenshots

Whenever a version tag (`v*`, e.g. `v0.2.0`) is pushed, the workflow automatically builds and attaches all artifacts to the corresponding GitHub Release.

*(Optional: Configure `RUNE_ANDROID_KEYSTORE_B64`, `RUNE_ANDROID_STORE_PASS`, `RUNE_ANDROID_KEY_ALIAS`, and `RUNE_ANDROID_KEY_PASS` as GitHub Secrets for signed Android release builds.)*
