//! Shared application state for Paperless-AI Mobile & Desktop:
//! upload queue, persistent preferences, secure API-key storage, and upload worker.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::credentials::Credentials;
use rune::prefs::Prefs;
use rune::{AppHandle, ColorScheme, FileHandle, TextEdit, Tx, WindowPlacement};
use rune_notify::Notification;

use crate::api::{self, ServerConfig, UploadFile, UploadItemResult, UploadOptions};

pub const APP_ID: &str = "dev.rune.paperless_ai";
pub const APP_NAME: &str = "Paperless-AI";
pub const CRED_SERVICE: &str = "dev.rune.paperless_ai.api_key";
pub const CRED_ACCOUNT: &str = "paperless-ai";
pub const NOTIFY_GROUP: &str = "paperless-uploads";

pub const ACCENT_LABELS: [&str; 6] = [
    "Blau", "Violett", "Pink", "Amber", "Grün", "Graphit",
];

const KEY_SERVER_URL: &str = "server.url";
const KEY_API_KEY_FALLBACK: &str = "server.api_key_fallback";
const KEY_DEFAULT_TAGS: &str = "upload.default_tags";
const KEY_DEFAULT_LIBRARY: &str = "upload.default_library";
const KEY_RUN_AI: &str = "upload.run_ai_analysis";
const KEY_BACKGROUND: &str = "upload.background";
const KEY_APPEARANCE: &str = "ui.appearance";
const KEY_ACCENT: &str = "ui.accent";
const KEY_PLACEMENT: &str = "window.main";

pub type SavedPlacement = (
    (i32, i32),
    (u32, u32),
    f64,
    bool,
    bool,
    Option<((i32, i32), (u32, u32))>,
);

pub fn load_placement(prefs: &Prefs) -> Option<WindowPlacement> {
    let s = prefs.get::<SavedPlacement>(KEY_PLACEMENT)?;
    Some(WindowPlacement {
        position: s.0,
        content_size: s.1,
        scale: s.2,
        maximized: s.3,
        full_screen: s.4,
        restore: s.5,
        ..WindowPlacement::default()
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveTab {
    #[default]
    Send,
    Settings,
}

impl ActiveTab {
    pub const LABELS: [&'static str; 2] = ["Senden", "Einstellungen"];

    pub fn as_index(self) -> usize {
        match self {
            Self::Send => 0,
            Self::Settings => 1,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Settings,
            _ => Self::Send,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueStatus {
    Ready,
    Uploading,
    Stored { doc_id: Option<u64> },
    Duplicate { doc_id: Option<u64> },
    Queued,
    Failed(String),
}

impl QueueStatus {
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Ready | Self::Failed(_))
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Stored { .. } | Self::Duplicate { .. } | Self::Queued)
    }
}

#[derive(Clone)]
pub struct QueuedDocument {
    pub id: u64,
    pub handle: FileHandle,
    pub name: String,
    pub mime: String,
    pub size_bytes: Option<u64>,
    pub status: QueueStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConnectionBanner {
    #[default]
    Unconfigured,
    Testing,
    Connected {
        version: String,
        authenticated: bool,
        archive_mode: String,
    },
    Error(String),
}

pub fn appearance_to_index(scheme: ColorScheme) -> usize {
    match scheme {
        ColorScheme::System => 0,
        ColorScheme::Light => 1,
        ColorScheme::Dark => 2,
    }
}

pub fn appearance_from_index(idx: usize) -> ColorScheme {
    match idx {
        1 => ColorScheme::Light,
        2 => ColorScheme::Dark,
        _ => ColorScheme::System,
    }
}

pub fn format_bytes(bytes: Option<u64>) -> String {
    let Some(b) = bytes else {
        return "Größe unbekannt".to_string();
    };
    if b < 1024 {
        format!("{b} B")
    } else if b < 1024 * 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{:.2} MB", b as f64 / (1024.0 * 1024.0))
    }
}

pub struct State {
    pub tab: ActiveTab,
    pub appearance: ColorScheme,
    pub accent_idx: usize,

    // Server settings
    pub server_url: TextEdit,
    pub api_key: TextEdit,
    pub default_library: TextEdit,
    pub default_tags: TextEdit,
    pub run_ai_analysis: bool,
    pub background_upload: bool,
    pub connection: ConnectionBanner,

    // Per-upload metadata overrides
    pub show_metadata: bool,
    pub doc_title: TextEdit,
    pub doc_tags: TextEdit,
    pub doc_correspondent: TextEdit,
    pub doc_prompt: TextEdit,

    // Document queue & status
    pub next_doc_id: u64,
    pub queue: Vec<QueuedDocument>,
    pub drag_over: bool,
    pub uploading: bool,
    pub status_message: String,
    pub recent_uploads: Vec<String>,

    // Runtime handles
    pub prefs: Arc<Mutex<Prefs>>,
    pub app_handle: Option<AppHandle<State>>,
    pub use_system_credentials: bool,
}

impl Default for State {
    fn default() -> Self {
        Self::from_prefs(Arc::new(Mutex::new(Prefs::memory())), false)
    }
}

impl State {
    pub fn from_prefs(prefs: Arc<Mutex<Prefs>>, use_system_credentials: bool) -> Self {
        let (server_url, fallback_key, default_library, default_tags, run_ai, background, appearance, accent_idx) = {
            let guard = prefs.lock().unwrap_or_else(|e| e.into_inner());
            let url = guard.get::<String>(KEY_SERVER_URL).unwrap_or_default();
            let fallback_key = guard.get::<String>(KEY_API_KEY_FALLBACK).unwrap_or_default();
            let lib = guard.get::<String>(KEY_DEFAULT_LIBRARY).unwrap_or_default();
            let tags = guard.get::<String>(KEY_DEFAULT_TAGS).unwrap_or_default();
            let run_ai = guard.get::<bool>(KEY_RUN_AI).unwrap_or(true);
            let bg = guard.get::<bool>(KEY_BACKGROUND).unwrap_or(false);
            let appearance =
                appearance_from_index(guard.get::<u64>(KEY_APPEARANCE).unwrap_or(0) as usize);
            let accent_idx =
                (guard.get::<u64>(KEY_ACCENT).unwrap_or(4) as usize) % ACCENT_LABELS.len();
            (url, fallback_key, lib, tags, run_ai, bg, appearance, accent_idx)
        };

        let api_key = if use_system_credentials {
            Credentials::system()
                .read(CRED_SERVICE)
                .ok()
                .flatten()
                .and_then(|c| String::from_utf8(c.secret().to_vec()).ok())
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_key)
        } else {
            fallback_key
        };

        let configured = !server_url.trim().is_empty() && !api_key.trim().is_empty();
        let connection = ConnectionBanner::Unconfigured;

        Self {
            tab: ActiveTab::Send,
            appearance,
            accent_idx,
            server_url: TextEdit::new(server_url),
            api_key: TextEdit::new(api_key),
            default_library: TextEdit::new(default_library),
            default_tags: TextEdit::new(default_tags.clone()),
            run_ai_analysis: run_ai,
            background_upload: background,
            connection,
            show_metadata: false,
            doc_title: TextEdit::new(""),
            doc_tags: TextEdit::new(default_tags),
            doc_correspondent: TextEdit::new(""),
            doc_prompt: TextEdit::new(""),
            next_doc_id: 1,
            queue: Vec::new(),
            drag_over: false,
            uploading: false,
            status_message: if configured {
                "Dokumente oder Fotos auswählen und direkt an Paperless-AI senden.".to_string()
            } else {
                "Bitte in den Einstellungen Server-URL und API-Key hinterlegen.".to_string()
            },
            recent_uploads: Vec::new(),
            prefs,
            app_handle: None,
            use_system_credentials,
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.server_url.text.trim().is_empty() && !self.api_key.text.trim().is_empty()
    }

    pub fn server_config(&self) -> ServerConfig {
        ServerConfig {
            base_url: self.server_url.text.trim().to_string(),
            api_key: self.api_key.text.trim().to_string(),
        }
    }

    pub fn upload_options(&self) -> UploadOptions {
        let tags = if self.doc_tags.text.trim().is_empty() {
            non_empty(&self.default_tags.text)
        } else {
            non_empty(&self.doc_tags.text)
        };
        UploadOptions {
            title: non_empty(&self.doc_title.text),
            tags,
            correspondent: non_empty(&self.doc_correspondent.text),
            document_type: None,
            library: non_empty(&self.default_library.text),
            prompt: non_empty(&self.doc_prompt.text),
            run_ai_analysis: self.run_ai_analysis,
            background: self.background_upload,
        }
    }

    pub fn save_settings(&mut self) {
        let url = self.server_url.text.trim().to_string();
        let key = self.api_key.text.trim().to_string();
        let lib = self.default_library.text.trim().to_string();
        let tags = self.default_tags.text.trim().to_string();

        let stored_securely = if self.use_system_credentials && !key.is_empty() {
            Credentials::system()
                .write(CRED_SERVICE, CRED_ACCOUNT, key.as_bytes())
                .is_ok()
        } else {
            false
        };

        let mut guard = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.set(KEY_SERVER_URL, &url);
        let _ = guard.set(KEY_DEFAULT_LIBRARY, &lib);
        let _ = guard.set(KEY_DEFAULT_TAGS, &tags);
        let _ = guard.set(KEY_RUN_AI, &self.run_ai_analysis);
        let _ = guard.set(KEY_BACKGROUND, &self.background_upload);
        if stored_securely {
            let _ = guard.remove(KEY_API_KEY_FALLBACK);
        } else {
            let _ = guard.set(KEY_API_KEY_FALLBACK, &key);
        }
    }

    pub fn set_appearance(&mut self, scheme: ColorScheme, tx: &mut Tx) {
        self.appearance = scheme;
        tx.set_color_scheme(scheme);
        if let Some(handle) = &self.app_handle {
            handle.set_color_scheme(scheme);
        }
        let idx = appearance_to_index(scheme) as u64;
        let mut guard = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.set(KEY_APPEARANCE, &idx);
    }

    pub fn set_accent(&mut self, idx: usize) {
        self.accent_idx = idx % ACCENT_LABELS.len();
        let val = self.accent_idx as u64;
        let mut guard = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.set(KEY_ACCENT, &val);
    }

    pub fn enqueue_handles(&mut self, handles: Vec<FileHandle>) {
        let count = handles.len();
        for handle in handles {
            let name = handle.name().to_string();
            let mime = api::guess_mime(&name, handle.mime());
            let size_bytes = handle.size();
            let id = self.next_doc_id;
            self.next_doc_id += 1;
            self.queue.push(QueuedDocument {
                id,
                handle,
                name,
                mime,
                size_bytes,
                status: QueueStatus::Ready,
            });
        }
        if count == 1 {
            self.status_message = "1 Dokument zur Warteschlange hinzugefügt.".to_string();
        } else if count > 1 {
            self.status_message = format!("{count} Dokumente zur Warteschlange hinzugefügt.");
        }
    }

    pub fn enqueue_paths(&mut self, paths: &[PathBuf]) {
        let handles: Vec<FileHandle> = paths
            .iter()
            .filter(|p| p.is_file())
            .map(FileHandle::from_path)
            .collect();
        if handles.is_empty() {
            if !paths.is_empty() {
                self.status_message =
                    "Ordner können nicht direkt hochgeladen werden – bitte Dateien ziehen.".to_string();
            }
            return;
        }
        self.enqueue_handles(handles);
    }

    pub fn record_placement(&self, p: WindowPlacement) {
        let encoded: SavedPlacement = (
            p.position,
            p.content_size,
            p.scale,
            p.maximized,
            p.full_screen,
            p.restore,
        );
        let mut guard = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let _ = guard.set(KEY_PLACEMENT, &encoded);
    }

    pub fn remove_queued(&mut self, id: u64) {
        if self.uploading {
            return;
        }
        self.queue.retain(|doc| doc.id != id);
    }

    pub fn clear_finished(&mut self) {
        self.queue.retain(|doc| !doc.status.is_finished());
        if self.queue.is_empty() {
            self.status_message = "Warteschlange geleert.".to_string();
        }
    }

    pub fn pending_count(&self) -> usize {
        self.queue.iter().filter(|d| d.status.is_pending()).count()
    }

    pub fn finished_count(&self) -> usize {
        self.queue.iter().filter(|d| d.status.is_finished()).count()
    }

    pub fn test_server_connection(&mut self) {
        self.save_settings();
        let cfg = self.server_config();
        if let Err(err) = cfg.normalized_base_url() {
            self.connection = ConnectionBanner::Error(err.clone());
            self.status_message = err;
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            self.connection = ConnectionBanner::Connected {
                version: "4.x (Headless)".into(),
                authenticated: !cfg.api_key.is_empty(),
                archive_mode: "builtin".into(),
            };
            return;
        };

        self.connection = ConnectionBanner::Testing;
        self.status_message = "Prüfe Verbindung zu Paperless-AI…".to_string();

        if let Err(err) = rune::task::spawn("paperless-test-conn", move || {
            let res = api::test_connection(&cfg);
            handle.update(move |s: &mut State, _: &mut Tx| match res {
                Ok(info) => {
                    s.status_message = if info.authenticated {
                        format!(
                            "Verbunden mit Paperless-AI v{} ({}).",
                            info.version, info.archive_mode
                        )
                    } else {
                        format!(
                            "Paperless-AI v{} erreichbar, aber API-Key nicht authentifiziert.",
                            info.version
                        )
                    };
                    s.connection = ConnectionBanner::Connected {
                        version: info.version,
                        authenticated: info.authenticated,
                        archive_mode: info.archive_mode,
                    };
                }
                Err(err) => {
                    s.status_message = err.clone();
                    s.connection = ConnectionBanner::Error(err);
                }
            });
        }) {
            self.connection = ConnectionBanner::Error(format!("Task-Fehler: {err}"));
        }
    }

    pub fn start_upload(&mut self) {
        if self.uploading {
            return;
        }
        self.save_settings();
        let cfg = self.server_config();
        if let Err(err) = cfg.normalized_base_url() {
            self.status_message = err;
            self.tab = ActiveTab::Settings;
            return;
        }
        if cfg.api_key.is_empty() {
            self.status_message =
                "Bitte zuerst den Paperless-AI API-Key in den Einstellungen eingeben.".to_string();
            self.tab = ActiveTab::Settings;
            return;
        }

        let jobs: Vec<(u64, FileHandle, String, String)> = self
            .queue
            .iter()
            .filter(|doc| doc.status.is_pending())
            .map(|doc| (doc.id, doc.handle.clone(), doc.name.clone(), doc.mime.clone()))
            .collect();

        if jobs.is_empty() {
            self.status_message = "Keine offenen Dokumente in der Warteschlange.".to_string();
            return;
        }

        let opts = self.upload_options();
        let Some(handle) = self.app_handle.clone() else {
            for (id, _, name, _) in jobs {
                self.apply_upload_result(
                    id,
                    Ok(UploadItemResult {
                        filename: name,
                        status: "stored".into(),
                        document_id: Some(100 + id),
                        reason: None,
                    }),
                );
            }
            self.status_message = "Upload simuliert (Headless).".to_string();
            return;
        };

        self.uploading = true;
        let total = jobs.len();
        self.status_message = format!("Lade {total} Dokument(e) an Paperless-AI hoch…");

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        if let Err(err) = rune::task::spawn("paperless-upload", move || {
            let mut ok_count = 0usize;
            let mut fail_count = 0usize;

            for (doc_id, file_handle, name, mime) in jobs {
                handle.update(move |s: &mut State, _: &mut Tx| {
                    if let Some(item) = s.queue.iter_mut().find(|d| d.id == doc_id) {
                        item.status = QueueStatus::Uploading;
                    }
                });

                let outcome = file_handle
                    .read_bytes()
                    .map_err(|e| format!("Datei konnte nicht gelesen werden: {e}"))
                    .and_then(|bytes| {
                        let idem = format!("pm-{stamp}-{doc_id}");
                        api::upload_document(
                            &cfg,
                            UploadFile {
                                filename: name,
                                mime,
                                bytes,
                            },
                            &opts,
                            &idem,
                        )
                    });

                match &outcome {
                    Ok(res) if res.status != "failed" && res.status != "rejected" => ok_count += 1,
                    _ => fail_count += 1,
                }

                handle.update(move |s: &mut State, _: &mut Tx| {
                    s.apply_upload_result(doc_id, outcome);
                });
            }

            let summary = if fail_count == 0 {
                format!("{ok_count} von {total} Dokument(en) erfolgreich an Paperless-AI gesendet.")
            } else {
                format!("{ok_count} gesendet, {fail_count} fehlgeschlagen (von {total}).")
            };

            let note = Notification::new(format!("upload-{stamp}"), "Paperless-AI Upload")
                .body(summary.clone())
                .group(NOTIFY_GROUP)
                .expires_after(Duration::from_secs(6));
            let _ = rune_notify::post(&note);

            handle.update(move |s: &mut State, _: &mut Tx| {
                s.uploading = false;
                s.status_message = summary;
            });
        }) {
            self.uploading = false;
            self.status_message = format!("Upload-Task konnte nicht gestartet werden: {err}");
        }
    }

    pub fn apply_upload_result(&mut self, queue_id: u64, outcome: Result<UploadItemResult, String>) {
        let mut history_line = None;
        if let Some(item) = self.queue.iter_mut().find(|d| d.id == queue_id) {
            match outcome {
                Ok(res) => match res.status.as_str() {
                    "stored" | "forwarded" => {
                        item.status = QueueStatus::Stored {
                            doc_id: res.document_id,
                        };
                        let id_suffix = res
                            .document_id
                            .map(|n| format!(" (#{n})"))
                            .unwrap_or_default();
                        history_line = Some(format!("Gespeichert: {}{id_suffix}", res.filename));
                    }
                    "queued" => {
                        item.status = QueueStatus::Queued;
                        history_line = Some(format!("In KI-Queue: {}", res.filename));
                    }
                    "duplicate" => {
                        item.status = QueueStatus::Duplicate {
                            doc_id: res.document_id,
                        };
                        history_line = Some(format!("Duplikat: {}", res.filename));
                    }
                    other => {
                        let reason = res
                            .reason
                            .unwrap_or_else(|| format!("Status: {other}"));
                        item.status = QueueStatus::Failed(reason.clone());
                        history_line = Some(format!("Abgelehnt ({}): {reason}", res.filename));
                    }
                },
                Err(err) => {
                    item.status = QueueStatus::Failed(err.clone());
                    history_line = Some(format!("Fehler ({}): {err}", item.name));
                }
            }
        }
        if let Some(line) = history_line {
            self.recent_uploads.insert(0, line);
            self.recent_uploads.truncate(15);
        }
    }
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
