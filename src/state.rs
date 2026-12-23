//! Shared application state for Paperless-AI Mobile & Desktop:
//! upload queue, persistent preferences, secure API-key storage, and upload worker.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::credentials::Credentials;
use rune::prefs::Prefs;
use rune::{
    AppHandle, ColorScheme, Drag, FileDialogOptions, FileHandle, Image, ImageCache, Live,
    MagnifyEvent, Phase, SharedContent, TextEdit, Tx, Waker, WheelEvent, WindowPlacement,
};
#[cfg(target_os = "android")]
use rune::Share;
use rune_notify::Notification;

use crate::api::{
    self, ChatRole, ChatStreamEvent, ChatTurn, DocumentDetail, DocumentItem, DocumentUpdate,
    MetadataCatalog, RagSource, ServerConfig, UploadFile, UploadItemResult, UploadOptions,
};

pub const APP_ID: &str = "dev.rune.paperless_ai";
pub const APP_NAME: &str = "Paperless-AI";
pub const CRED_SERVICE: &str = "dev.rune.paperless_ai.api_key";
pub const CRED_ACCOUNT: &str = "paperless-ai";
pub const NOTIFY_GROUP: &str = "paperless-uploads";

pub const ACCENT_LABELS: [&str; 6] = [
    "Blau", "Violett", "Pink", "Amber", "Grün", "Graphit",
];

pub const DOC_SORT_LABELS: [&str; 3] = ["Neueste", "Datum", "Titel"];
pub const DOC_SORT_KEYS: [&str; 3] = ["-added", "-created", "title"];

pub const CAMERA_CAPTURE_URL: &str = "https://paperless-camera.local/capture";
pub const CAMERA_CLEANUP_URL: &str = "https://paperless-camera.local/cleanup";
pub const CAMERA_EPHEMERAL_SUBJECT: &str = "__paperless_camera_ephemeral__";

#[derive(Clone, Copy, Debug)]
pub struct UploadPreset {
    pub label: &'static str,
    pub tags: &'static str,
    pub prompt: &'static str,
}

pub const UPLOAD_PRESETS: [UploadPreset; 4] = [
    UploadPreset {
        label: "Rechnung",
        tags: "Rechnung",
        prompt: "Rechnungsbetrag, Datum, Aussteller und Rechnungsnummer erkennen.",
    },
    UploadPreset {
        label: "Steuer",
        tags: "Steuer, Beleg",
        prompt: "Steuerrelevanter Beleg: Aussteller, Gesamtbetrag und Steuerjahr erfassen.",
    },
    UploadPreset {
        label: "Garantie",
        tags: "Garantie, Kaufbeleg",
        prompt: "Produktname, Händler, Kaufdatum und Garantiezeitraum erkennen.",
    },
    UploadPreset {
        label: "Vertrag",
        tags: "Vertrag",
        prompt: "Vertragspartner, Vertragsbeginn und Kündigungsfrist erkennen.",
    },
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

pub const ARCHIVE_CHAT_PROMPTS: [&str; 3] = [
    "Welche Rechnungen aus 2026 habe ich?",
    "Fasse meine letzten Steuerbelege zusammen",
    "Welche Verträge haben eine Kündigungsfrist?",
];

pub const DOC_CHAT_PROMPTS: [&str; 3] = [
    "Fasse dieses Dokument kurz zusammen",
    "Welche Beträge und Fristen stehen hier?",
    "Wer ist der Absender und was ist zu tun?",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatScope {
    #[default]
    Archive,
    Document {
        id: u64,
        title: String,
    },
}

#[derive(Clone, Debug)]
pub struct ChatMessage {
    pub id: u64,
    pub role: ChatRole,
    pub content: String,
    pub sources: Vec<RagSource>,
    pub model: Option<String>,
    pub streaming: bool,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveTab {
    #[default]
    Send,
    Documents,
    Chat,
    Settings,
}

impl ActiveTab {
    pub const LABELS: [&'static str; 4] = ["Senden", "Dokumente", "Chat", "Einstellungen"];

    pub fn as_index(self) -> usize {
        match self {
            Self::Send => 0,
            Self::Documents => 1,
            Self::Chat => 2,
            Self::Settings => 3,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Documents,
            2 => Self::Chat,
            3 => Self::Settings,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadNoticeKind {
    Success,
    Partial,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadConfirmation {
    pub id: u64,
    pub kind: UploadNoticeKind,
    pub title: String,
    pub detail: String,
    pub uploaded_doc_id: Option<u64>,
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

pub const LIGHTBOX_MIN_ZOOM: f32 = 1.0;
pub const LIGHTBOX_MAX_ZOOM: f32 = 5.0;
pub const LIGHTBOX_STEP_FACTOR: f32 = 1.4;
pub const LIGHTBOX_DOUBLE_TAP_ZOOM: f32 = 2.5;
const LIGHTBOX_DOUBLE_TAP_WINDOW_SECS: f64 = 0.35;
const LIGHTBOX_DOUBLE_TAP_SLOP: f32 = 40.0;

pub struct ImageLightbox {
    pub title: String,
    pub subtitle: Option<String>,
    pub image: Image,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub pan_live: Live<[f32; 2]>,
    pub stage_size: [f32; 2],
    pub drag_origin: Option<[f32; 2]>,
    pub drag_last: Option<[f32; 2]>,
    pub drag_moved: bool,
    pub last_tap: Option<(f64, [f32; 2])>,
    pub loading_full: bool,
    pub doc_id: Option<u64>,
}

impl ImageLightbox {
    pub fn new(
        title: String,
        subtitle: Option<String>,
        image: Image,
        loading_full: bool,
        doc_id: Option<u64>,
    ) -> Self {
        Self {
            title,
            subtitle,
            image,
            zoom: LIGHTBOX_MIN_ZOOM,
            pan: [0.0, 0.0],
            pan_live: Live::new([0.0, 0.0]),
            stage_size: [0.0, 0.0],
            drag_origin: None,
            drag_last: None,
            drag_moved: false,
            last_tap: None,
            loading_full,
            doc_id,
        }
    }

    pub fn effective_stage_size(&self, fallback: [f32; 2]) -> [f32; 2] {
        if self.stage_size[0] > 1.0 && self.stage_size[1] > 1.0 {
            self.stage_size
        } else {
            [fallback[0].max(1.0), fallback[1].max(1.0)]
        }
    }

    pub fn fitted_size_for(&self, stage: [f32; 2]) -> [f32; 2] {
        let avail_w = (stage[0] - 24.0).max(1.0);
        let avail_h = (stage[1] - 24.0).max(1.0);
        let natural = self
            .image
            .intrinsic_size()
            .or_else(|| self.image.size().map(|[w, h]| [w as f32, h as f32]));
        if let Some([nw, nh]) = natural
            && nw.is_finite()
            && nh.is_finite()
            && nw > 0.0
            && nh > 0.0
        {
            let k = (avail_w / nw).min(avail_h / nh);
            [nw * k, nh * k]
        } else {
            [avail_w, avail_h]
        }
    }

    pub fn clamp_pan_for(&self, stage: [f32; 2], zoom: f32, pan: [f32; 2]) -> [f32; 2] {
        let [fw, fh] = self.fitted_size_for(stage);
        let max_x = ((fw * zoom - stage[0]) * 0.5).max(0.0);
        let max_y = ((fh * zoom - stage[1]) * 0.5).max(0.0);
        [
            if pan[0].is_finite() {
                pan[0].clamp(-max_x, max_x)
            } else {
                0.0
            },
            if pan[1].is_finite() {
                pan[1].clamp(-max_y, max_y)
            } else {
                0.0
            },
        ]
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoom > 1.01
    }

    pub fn zoom_at(&mut self, next_zoom: f32, local_anchor: [f32; 2]) {
        if !next_zoom.is_finite() {
            return;
        }
        let stage = self.effective_stage_size([380.0, 620.0]);
        let cur = self.zoom.clamp(LIGHTBOX_MIN_ZOOM, LIGHTBOX_MAX_ZOOM);
        let mut next = next_zoom.clamp(LIGHTBOX_MIN_ZOOM, LIGHTBOX_MAX_ZOOM);
        if next <= 1.005 {
            next = LIGHTBOX_MIN_ZOOM;
        }
        if next <= LIGHTBOX_MIN_ZOOM {
            self.reset_zoom();
            return;
        }
        let ratio = next / cur;
        let ax = if local_anchor[0].is_finite() {
            local_anchor[0] - stage[0] * 0.5
        } else {
            0.0
        };
        let ay = if local_anchor[1].is_finite() {
            local_anchor[1] - stage[1] * 0.5
        } else {
            0.0
        };
        let raw = [
            ax - (ax - self.pan[0]) * ratio,
            ay - (ay - self.pan[1]) * ratio,
        ];
        self.zoom = next;
        self.pan = self.clamp_pan_for(stage, next, raw);
        self.pan_live.set(self.pan);
    }

    pub fn pan_by(&mut self, delta: [f32; 2]) {
        if !delta[0].is_finite() || !delta[1].is_finite() {
            return;
        }
        let stage = self.effective_stage_size([380.0, 620.0]);
        let raw = [self.pan[0] + delta[0], self.pan[1] + delta[1]];
        self.pan = self.clamp_pan_for(stage, self.zoom, raw);
        self.pan_live.set(self.pan);
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = LIGHTBOX_MIN_ZOOM;
        self.pan = [0.0, 0.0];
        self.pan_live.set([0.0, 0.0]);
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
    pub active_preset: Option<usize>,
    pub doc_title: TextEdit,
    pub doc_tags: TextEdit,
    pub doc_correspondent: TextEdit,
    pub doc_prompt: TextEdit,

    // Document queue & status
    pub next_doc_id: u64,
    pub queue: Vec<QueuedDocument>,
    pub queue_previews: HashMap<u64, Image>,
    pub drag_over: bool,
    pub uploading: bool,
    pub status_message: String,
    pub recent_uploads: Vec<String>,
    pub upload_confirmation: Option<UploadConfirmation>,
    pub next_confirmation_id: u64,

    // Fullscreen image lightbox overlay
    pub lightbox: Option<ImageLightbox>,

    // Document archive browser & viewer
    pub doc_search: TextEdit,
    pub doc_sort_idx: usize,
    pub metadata: MetadataCatalog,
    pub metadata_loaded: bool,
    pub documents: Vec<DocumentItem>,
    pub docs_total: Option<u64>,
    pub docs_next_cursor: Option<String>,
    pub docs_loading: bool,
    pub docs_loading_more: bool,
    pub docs_loaded_once: bool,
    pub docs_dirty: bool,
    pub docs_error: Option<String>,
    pub selected_doc_id: Option<u64>,
    pub selected_detail: Option<DocumentDetail>,
    pub detail_loading: bool,
    pub detail_error: Option<String>,
    pub editing_doc: bool,
    pub edit_title: TextEdit,
    pub edit_correspondent: TextEdit,
    pub edit_doc_type: TextEdit,
    pub edit_created: TextEdit,
    pub edit_tags: TextEdit,
    pub edit_saving: bool,
    pub file_action_busy: bool,
    pub file_action_status: Option<String>,
    pub image_cache: Option<ImageCache>,
    pub thumbnails: HashMap<u64, Image>,
    pub thumb_in_flight: HashSet<u64>,
    pub thumb_failed: HashSet<u64>,

    // AI Chat (RAG whole-archive & single-document)
    pub chat_scope: ChatScope,
    pub chat_input: TextEdit,
    pub chat_messages: Vec<ChatMessage>,
    pub next_chat_id: u64,
    pub chat_streaming: bool,
    pub chat_status: Option<String>,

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
            active_preset: None,
            doc_title: TextEdit::new(""),
            doc_tags: TextEdit::new(default_tags),
            doc_correspondent: TextEdit::new(""),
            doc_prompt: TextEdit::new(""),
            next_doc_id: 1,
            queue: Vec::new(),
            queue_previews: HashMap::new(),
            drag_over: false,
            uploading: false,
            status_message: if configured {
                "Dokumente oder Fotos auswählen und direkt an Paperless-AI senden.".to_string()
            } else {
                "Bitte in den Einstellungen Server-URL und API-Key hinterlegen.".to_string()
            },
            recent_uploads: Vec::new(),
            upload_confirmation: None,
            next_confirmation_id: 1,
            lightbox: None,
            doc_search: TextEdit::new(""),
            doc_sort_idx: 0,
            metadata: MetadataCatalog::default(),
            metadata_loaded: false,
            documents: Vec::new(),
            docs_total: None,
            docs_next_cursor: None,
            docs_loading: false,
            docs_loading_more: false,
            docs_loaded_once: false,
            docs_dirty: false,
            docs_error: None,
            selected_doc_id: None,
            selected_detail: None,
            detail_loading: false,
            detail_error: None,
            editing_doc: false,
            edit_title: TextEdit::new(""),
            edit_correspondent: TextEdit::new(""),
            edit_doc_type: TextEdit::new(""),
            edit_created: TextEdit::new(""),
            edit_tags: TextEdit::new(""),
            edit_saving: false,
            file_action_busy: false,
            file_action_status: None,
            image_cache: None,
            thumbnails: HashMap::new(),
            thumb_in_flight: HashSet::new(),
            thumb_failed: HashSet::new(),
            chat_scope: ChatScope::Archive,
            chat_input: TextEdit::new(""),
            chat_messages: Vec::new(),
            next_chat_id: 1,
            chat_streaming: false,
            chat_status: None,
            prefs,
            app_handle: None,
            use_system_credentials,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.image_cache = Some(ImageCache::new(waker));
    }

    fn ensure_image_cache(&mut self) -> &ImageCache {
        self.image_cache
            .get_or_insert_with(|| ImageCache::new(Arc::new(|| {})))
    }

    pub fn cache_thumbnail_bytes(&mut self, doc_id: u64, bytes: Vec<u8>) -> Image {
        let img = self.ensure_image_cache().load(Arc::<[u8]>::from(bytes));
        self.thumbnails.insert(doc_id, img.clone());
        self.thumb_in_flight.remove(&doc_id);
        self.thumb_failed.remove(&doc_id);
        img
    }

    pub fn open_documents_tab(&mut self) {
        self.tab = ActiveTab::Documents;
        if self.is_configured() && (!self.docs_loaded_once || self.docs_dirty) && !self.docs_loading
        {
            self.load_documents(false);
        }
    }

    pub fn open_chat_tab(&mut self) {
        self.tab = ActiveTab::Chat;
    }

    pub fn start_chat_for_document(&mut self, id: u64, title: String) {
        let next = ChatScope::Document { id, title };
        if self.chat_scope != next {
            self.chat_scope = next;
            self.chat_messages.clear();
            self.chat_status = None;
        }
        self.tab = ActiveTab::Chat;
    }

    pub fn switch_chat_to_archive(&mut self) {
        if self.chat_streaming {
            return;
        }
        if self.chat_scope != ChatScope::Archive {
            self.chat_scope = ChatScope::Archive;
            self.chat_messages.clear();
            self.chat_status = None;
        }
    }

    pub fn clear_chat(&mut self) {
        if self.chat_streaming {
            return;
        }
        self.chat_messages.clear();
        self.chat_status = None;
    }

    pub fn send_chat_prompt(&mut self, prompt: &str) {
        if self.chat_streaming {
            return;
        }
        self.chat_input = TextEdit::new(prompt);
        self.send_chat_message();
    }

    pub fn copy_chat_message(&mut self, msg_id: u64, tx: &mut Tx) {
        if let Some(msg) = self.chat_messages.iter().find(|m| m.id == msg_id)
            && !msg.content.trim().is_empty()
        {
            tx.copy(msg.content.clone());
            self.chat_status = Some("Antwort in Zwischenablage kopiert.".to_string());
        }
    }

    pub fn open_chat_source_document(&mut self, doc_id: u64) {
        self.tab = ActiveTab::Documents;
        if self.is_configured() && !self.docs_loaded_once && !self.docs_loading {
            self.load_documents(false);
        }
        self.select_document(doc_id);
    }

    pub fn send_chat_message(&mut self) {
        if self.chat_streaming {
            return;
        }
        let prompt = self.chat_input.text.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        let cfg = self.server_config();
        if let Err(err) = cfg.normalized_base_url() {
            self.chat_status = Some(err);
            return;
        }
        if cfg.api_key.is_empty() {
            self.chat_status = Some(
                "Bitte zuerst den Paperless-AI API-Key in den Einstellungen hinterlegen."
                    .to_string(),
            );
            return;
        }

        let history: Vec<ChatTurn> = self
            .chat_messages
            .iter()
            .filter(|m| !m.streaming && m.error.is_none() && !m.content.trim().is_empty())
            .map(|m| ChatTurn {
                role: m.role,
                content: m.content.clone(),
            })
            .collect();

        let user_id = self.next_chat_id;
        self.next_chat_id += 1;
        self.chat_messages.push(ChatMessage {
            id: user_id,
            role: ChatRole::User,
            content: prompt.clone(),
            sources: Vec::new(),
            model: None,
            streaming: false,
            error: None,
        });

        let assistant_id = self.next_chat_id;
        self.next_chat_id += 1;
        self.chat_messages.push(ChatMessage {
            id: assistant_id,
            role: ChatRole::Assistant,
            content: String::new(),
            sources: Vec::new(),
            model: None,
            streaming: true,
            error: None,
        });

        self.chat_input = TextEdit::new("");
        self.chat_status = Some("Suche relevante Dokumente & generiere Antwort…".to_string());

        let scope = self.chat_scope.clone();
        let Some(handle) = self.app_handle.clone() else {
            if let Some(msg) = self.chat_messages.iter_mut().find(|m| m.id == assistant_id) {
                msg.streaming = false;
                msg.content = match &scope {
                    ChatScope::Archive => format!("Antwort (Headless) auf: „{prompt}“"),
                    ChatScope::Document { title, .. } => {
                        format!("Dokument-Antwort (Headless) zu „{title}“.")
                    }
                };
            }
            self.chat_status = None;
            return;
        };

        self.chat_streaming = true;

        if let Err(err) = rune::task::spawn("paperless-chat", move || {
            let stream_handle = handle.clone();
            let mut on_event = move |ev: ChatStreamEvent| {
                stream_handle.update(move |s: &mut State, _: &mut Tx| {
                    let Some(msg) = s.chat_messages.iter_mut().find(|m| m.id == assistant_id) else {
                        return;
                    };
                    match ev {
                        ChatStreamEvent::Sources(sources) => {
                            msg.sources = sources;
                        }
                        ChatStreamEvent::Status(status) => {
                            s.chat_status = Some(status);
                        }
                        ChatStreamEvent::Delta(delta) => {
                            msg.content.push_str(&delta);
                            s.chat_status = Some("Antwortet…".to_string());
                        }
                        ChatStreamEvent::Done { model } => {
                            msg.streaming = false;
                            if model.is_some() {
                                msg.model = model;
                            }
                            s.chat_streaming = false;
                            s.chat_status = None;
                        }
                        ChatStreamEvent::Error(err) => {
                            msg.streaming = false;
                            msg.error = Some(err.clone());
                            s.chat_streaming = false;
                            s.chat_status = Some(err);
                        }
                    }
                });
            };

            let res = match &scope {
                ChatScope::Archive => api::stream_rag_chat(&cfg, &prompt, &history, &mut on_event),
                ChatScope::Document { id, .. } => {
                    api::stream_document_chat(&cfg, *id, &prompt, &history, &mut on_event)
                }
            };

            if let Err(err) = res {
                handle.update(move |s: &mut State, _: &mut Tx| {
                    s.chat_streaming = false;
                    s.chat_status = Some(err.clone());
                    if let Some(msg) = s.chat_messages.iter_mut().find(|m| m.id == assistant_id) {
                        msg.streaming = false;
                        msg.error = Some(err);
                    }
                });
            } else {
                handle.update(move |s: &mut State, _: &mut Tx| {
                    s.chat_streaming = false;
                    if let Some(msg) = s.chat_messages.iter_mut().find(|m| m.id == assistant_id) {
                        msg.streaming = false;
                        if msg.content.trim().is_empty() && msg.error.is_none() {
                            msg.content = "Keine Antwort vom KI-Modell erhalten.".to_string();
                        }
                    }
                    if s.chat_status.as_deref() == Some("Antwortet…") {
                        s.chat_status = None;
                    }
                });
            }
        }) {
            self.chat_streaming = false;
            self.chat_status = Some(format!("Chat-Task fehlgeschlagen: {err}"));
            if let Some(msg) = self.chat_messages.iter_mut().find(|m| m.id == assistant_id) {
                msg.streaming = false;
                msg.error = Some(format!("Chat-Task fehlgeschlagen: {err}"));
            }
        }
    }

    pub fn set_doc_sort(&mut self, idx: usize) {
        let clamped = idx % DOC_SORT_KEYS.len();
        if self.doc_sort_idx == clamped {
            return;
        }
        self.doc_sort_idx = clamped;
        if self.is_configured() {
            self.load_documents(false);
        }
    }

    pub fn clear_doc_search(&mut self) {
        if self.doc_search.text.is_empty() {
            return;
        }
        self.doc_search = TextEdit::new("");
        if self.is_configured() {
            self.load_documents(false);
        }
    }

    pub fn filter_by_tag(&mut self, tag_name: Option<&str>) {
        let next = match tag_name {
            None => String::new(),
            Some(name) if name.contains(' ') => format!("tag:\"{name}\""),
            Some(name) => format!("tag:{name}"),
        };
        if self.doc_search.text.trim() == next {
            return;
        }
        self.doc_search = TextEdit::new(next);
        if self.is_configured() {
            self.load_documents(false);
        }
    }

    pub fn copy_selected_ocr_text(&mut self, tx: &mut Tx) {
        let Some(id) = self.selected_doc_id else {
            return;
        };
        let Some(detail) = self.selected_detail.as_ref().filter(|d| d.item.id == id) else {
            return;
        };
        let content = detail.content.trim();
        if content.is_empty() {
            self.file_action_status = Some("Kein OCR-Text zum Kopieren vorhanden.".to_string());
            return;
        }
        tx.copy(content.to_string());
        self.file_action_status = Some("Erkannter Text in Zwischenablage kopiert.".to_string());
    }

    pub fn auto_connect_on_startup(&mut self) {
        if !self.is_configured() || self.connection != ConnectionBanner::Unconfigured {
            return;
        }
        let cfg = self.server_config();
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        self.connection = ConnectionBanner::Testing;
        let _ = rune::task::spawn("paperless-auto-connect", move || {
            let res = api::test_connection(&cfg);
            handle.update(move |s: &mut State, _: &mut Tx| match res {
                Ok(info) => {
                    s.connection = ConnectionBanner::Connected {
                        version: info.version,
                        authenticated: info.authenticated,
                        archive_mode: info.archive_mode,
                    };
                }
                Err(err) => {
                    s.connection = ConnectionBanner::Error(err);
                }
            });
        });
    }

    pub fn load_documents(&mut self, append: bool) {
        if self.docs_loading || (append && self.docs_loading_more) {
            return;
        }
        let cfg = self.server_config();
        if let Err(err) = cfg.normalized_base_url() {
            self.docs_error = Some(err);
            return;
        }
        if cfg.api_key.is_empty() {
            self.docs_error = Some(
                "Bitte zuerst den Paperless-AI API-Key in den Einstellungen hinterlegen."
                    .to_string(),
            );
            return;
        }

        let cursor = if append {
            match self.docs_next_cursor.clone() {
                Some(c) => Some(c),
                None => return,
            }
        } else {
            None
        };

        let Some(handle) = self.app_handle.clone() else {
            self.docs_loaded_once = true;
            self.docs_dirty = false;
            self.docs_error = None;
            return;
        };

        let query = self.doc_search.text.trim().to_string();
        let sort_key = DOC_SORT_KEYS[self.doc_sort_idx % DOC_SORT_KEYS.len()].to_string();
        let need_metadata = !self.metadata_loaded || !append;

        if append {
            self.docs_loading_more = true;
        } else {
            self.docs_loading = true;
            self.docs_error = None;
        }

        if let Err(err) = rune::task::spawn("paperless-docs-list", move || {
            let meta_res = if need_metadata {
                api::fetch_metadata(&cfg).ok()
            } else {
                None
            };
            let list_res = api::list_documents(&cfg, &query, &sort_key, cursor.as_deref(), 25);

            handle.update(move |s: &mut State, _: &mut Tx| {
                s.docs_loading = false;
                s.docs_loading_more = false;
                if let Some(meta) = meta_res {
                    s.metadata = meta;
                    s.metadata_loaded = true;
                }
                match list_res {
                    Ok(page) => {
                        s.docs_loaded_once = true;
                        s.docs_dirty = false;
                        s.docs_error = None;
                        s.docs_total = page.count;
                        s.docs_next_cursor = page.next_cursor;

                        let new_ids: Vec<u64> = page.results.iter().map(|d| d.id).collect();
                        if append {
                            for doc in page.results {
                                if !s.documents.iter().any(|existing| existing.id == doc.id) {
                                    s.documents.push(doc);
                                }
                            }
                        } else {
                            s.documents = page.results;
                            // Refresh selected document if still present, or auto-select first on desktop.
                            if let Some(sel) = s.selected_doc_id
                                && !s.documents.iter().any(|d| d.id == sel)
                            {
                                s.selected_doc_id = None;
                                s.selected_detail = None;
                            }
                            if !cfg!(target_os = "android")
                                && s.selected_doc_id.is_none()
                                && let Some(first_id) = s.documents.first().map(|d| d.id)
                            {
                                s.select_document(first_id);
                            }
                        }
                        s.fetch_thumbnails_for(new_ids);
                    }
                    Err(err) => {
                        s.docs_error = Some(err);
                    }
                }
            });
        }) {
            self.docs_loading = false;
            self.docs_loading_more = false;
            self.docs_error = Some(format!("Task-Fehler: {err}"));
        }
    }

    pub fn select_document(&mut self, id: u64) {
        if self.selected_doc_id != Some(id) {
            self.editing_doc = false;
            self.edit_saving = false;
        }
        self.selected_doc_id = Some(id);
        self.detail_error = None;
        self.file_action_status = None;

        if self
            .selected_detail
            .as_ref()
            .is_some_and(|detail| detail.item.id == id)
        {
            self.fetch_thumbnails_for(vec![id]);
            return;
        }

        let cfg = self.server_config();
        let Some(handle) = self.app_handle.clone() else {
            if let Some(doc) = self.documents.iter().find(|d| d.id == id).cloned() {
                self.selected_detail = Some(DocumentDetail {
                    url: format!("/documents/{id}"),
                    item: doc,
                    content: "Vorschautext (Headless-Modus).".to_string(),
                    has_archive: true,
                    note_count: None,
                });
            }
            return;
        };

        self.detail_loading = true;
        self.fetch_thumbnails_for(vec![id]);

        if let Err(err) = rune::task::spawn("paperless-doc-detail", move || {
            let res = api::fetch_document_detail(&cfg, id);
            handle.update(move |s: &mut State, _: &mut Tx| {
                if s.selected_doc_id != Some(id) {
                    return;
                }
                s.detail_loading = false;
                match res {
                    Ok(detail) => {
                        s.detail_error = None;
                        s.selected_detail = Some(detail);
                    }
                    Err(err) => {
                        s.detail_error = Some(err);
                    }
                }
            });
        }) {
            self.detail_loading = false;
            self.detail_error = Some(format!("Detail-Task fehlgeschlagen: {err}"));
        }
    }

    pub fn fetch_thumbnails_for(&mut self, ids: Vec<u64>) {
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        let cfg = self.server_config();
        if cfg.normalized_base_url().is_err() || cfg.api_key.trim().is_empty() {
            return;
        }

        let pending: Vec<u64> = ids
            .into_iter()
            .filter(|id| {
                !self.thumbnails.contains_key(id)
                    && !self.thumb_in_flight.contains(id)
                    && !self.thumb_failed.contains(id)
            })
            .take(25)
            .collect();

        if pending.is_empty() {
            return;
        }
        for &id in &pending {
            self.thumb_in_flight.insert(id);
        }

        let _ = rune::task::spawn("paperless-thumbs", move || {
            for id in pending {
                match api::fetch_thumbnail(&cfg, id) {
                    Ok(bytes) if !bytes.is_empty() => {
                        handle.update(move |s: &mut State, _: &mut Tx| {
                            s.cache_thumbnail_bytes(id, bytes);
                        });
                    }
                    _ => {
                        handle.update(move |s: &mut State, _: &mut Tx| {
                            s.thumb_in_flight.remove(&id);
                            s.thumb_failed.insert(id);
                        });
                    }
                }
            }
        });
    }

    pub fn selected_document_item(&self) -> Option<&DocumentItem> {
        let id = self.selected_doc_id?;
        if let Some(detail) = &self.selected_detail
            && detail.item.id == id
        {
            return Some(&detail.item);
        }
        self.documents.iter().find(|d| d.id == id)
    }

    pub fn begin_edit_document(&mut self) {
        let Some(doc) = self.selected_document_item().cloned() else {
            return;
        };
        self.edit_title = TextEdit::new(doc.title);
        self.edit_correspondent = TextEdit::new(
            doc.correspondent
                .map(|id| self.metadata.correspondent_name(id))
                .unwrap_or_default(),
        );
        self.edit_doc_type = TextEdit::new(
            doc.document_type
                .map(|id| self.metadata.document_type_name(id))
                .unwrap_or_default(),
        );
        self.edit_created = TextEdit::new(
            doc.created
                .as_deref()
                .map(|s| s.get(..10).unwrap_or(s))
                .unwrap_or_default(),
        );
        let tags_csv = doc
            .tags
            .iter()
            .map(|&tid| self.metadata.tag_name(tid))
            .collect::<Vec<_>>()
            .join(", ");
        self.edit_tags = TextEdit::new(tags_csv);
        self.editing_doc = true;
        self.edit_saving = false;
        self.file_action_status = None;
    }

    pub fn cancel_edit_document(&mut self) {
        self.editing_doc = false;
        self.edit_saving = false;
    }

    pub fn save_edit_document(&mut self) {
        if self.edit_saving {
            return;
        }
        let Some(id) = self.selected_doc_id else {
            return;
        };
        let title = self.edit_title.text.trim().to_string();
        if title.is_empty() {
            self.file_action_status = Some("Der Dokumenttitel darf nicht leer sein.".to_string());
            return;
        }
        let tags: Vec<String> = self
            .edit_tags
            .text
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();

        let update = DocumentUpdate {
            title: Some(title.clone()),
            created: non_empty(&self.edit_created.text),
            correspondent: non_empty(&self.edit_correspondent.text),
            document_type: non_empty(&self.edit_doc_type.text),
            tags,
        };

        let Some(handle) = self.app_handle.clone() else {
            if let Some(item) = self.documents.iter_mut().find(|d| d.id == id) {
                item.title = title.clone();
                item.created = update.created.clone();
            }
            if let Some(detail) = self.selected_detail.as_mut().filter(|d| d.item.id == id) {
                detail.item.title = title;
                detail.item.created = update.created;
            }
            self.editing_doc = false;
            self.file_action_status = Some("Änderungen gespeichert (Headless).".to_string());
            return;
        };

        let cfg = self.server_config();
        self.edit_saving = true;
        self.file_action_status = Some("Speichere Metadaten…".to_string());

        if let Err(err) = rune::task::spawn("paperless-doc-patch", move || {
            let res = api::update_document_metadata(&cfg, id, &update);
            let refreshed_meta = if res.is_ok() {
                api::fetch_metadata(&cfg).ok()
            } else {
                None
            };
            handle.update(move |s: &mut State, _: &mut Tx| {
                s.edit_saving = false;
                if let Some(meta) = refreshed_meta {
                    s.metadata = meta;
                    s.metadata_loaded = true;
                }
                match res {
                    Ok(updated) => {
                        if let Some(row) = s.documents.iter_mut().find(|d| d.id == id) {
                            *row = updated.item.clone();
                        }
                        s.selected_detail = Some(updated);
                        s.editing_doc = false;
                        s.file_action_status = Some("Metadaten gespeichert.".to_string());
                    }
                    Err(err) => {
                        s.file_action_status = Some(err);
                    }
                }
            });
        }) {
            self.edit_saving = false;
            self.file_action_status = Some(format!("Speicher-Task fehlgeschlagen: {err}"));
        }
    }

    pub fn open_selected_in_browser(&mut self, tx: &mut Tx) {
        let Some(id) = self.selected_doc_id else {
            return;
        };
        let detail_url = self
            .selected_detail
            .as_ref()
            .filter(|d| d.item.id == id)
            .map(|d| d.url.as_str())
            .unwrap_or("");
        match api::document_web_url(&self.server_config(), detail_url, id) {
            Ok(url) => match tx.open_url(&url) {
                Ok(()) => {
                    self.file_action_status = Some(format!("Im Browser geöffnet: {url}"));
                }
                Err(err) => {
                    self.file_action_status =
                        Some(format!("Browser konnte nicht geöffnet werden: {err}"));
                }
            },
            Err(err) => self.file_action_status = Some(err),
        }
    }

    pub fn open_selected_document_file(&mut self) {
        if self.file_action_busy {
            return;
        }
        let Some(id) = self.selected_doc_id else {
            return;
        };
        let fallback_name = self
            .selected_document_item()
            .and_then(|d| d.original_file_name.clone());
        let cfg = self.server_config();
        let Some(handle) = self.app_handle.clone() else {
            self.file_action_status = Some(format!("Dokument #{id} geöffnet (Headless)."));
            return;
        };

        self.file_action_busy = true;
        self.file_action_status = Some("Lade Dokumentdatei herunter…".to_string());

        if let Err(err) = rune::task::spawn("paperless-doc-open", move || {
            let res = api::download_document_file(&cfg, id, false, fallback_name.as_deref())
                .and_then(|file| {
                    let dir = std::env::temp_dir().join("paperless-ai-preview");
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| format!("Temporärordner nicht beschreibbar: {e}"))?;
                    let safe_name = sanitize_filename(&file.filename, id);
                    let path = dir.join(format!("doc-{id}-{safe_name}"));
                    std::fs::write(&path, &file.bytes)
                        .map_err(|e| format!("Datei konnte nicht gespeichert werden: {e}"))?;
                    Ok((path, file.filename))
                });

            match res {
                Ok((path, filename)) => {
                    #[cfg(not(target_os = "android"))]
                    {
                        let open_res = open_path_with_os(&path);
                        handle.update(move |s: &mut State, _: &mut Tx| {
                            s.file_action_busy = false;
                            match open_res {
                                Ok(()) => {
                                    s.file_action_status =
                                        Some(format!("Geöffnet: {filename}"));
                                }
                                Err(err) => {
                                    s.file_action_status = Some(format!(
                                        "Gespeichert unter {}, aber Viewer-Start fehlgeschlagen: {err}",
                                        path.display()
                                    ));
                                }
                            }
                        });
                    }
                    #[cfg(target_os = "android")]
                    {
                        handle.update(move |s: &mut State, tx: &mut Tx| {
                            s.file_action_busy = false;
                            let share = Share::new().title(filename.clone()).file(path);
                            tx.share(share, "doc-open-btn", |s: &mut State, res, _| match res {
                                Ok(_) => {
                                    s.file_action_status =
                                        Some("Datei an System-Viewer übergeben.".to_string());
                                }
                                Err(err) => {
                                    s.file_action_status =
                                        Some(format!("Teilen/Öffnen fehlgeschlagen: {err}"));
                                }
                            });
                        });
                    }
                }
                Err(err) => {
                    handle.update(move |s: &mut State, _: &mut Tx| {
                        s.file_action_busy = false;
                        s.file_action_status = Some(err);
                    });
                }
            }
        }) {
            self.file_action_busy = false;
            self.file_action_status = Some(format!("Download-Task fehlgeschlagen: {err}"));
        }
    }

    pub fn save_selected_document_file(&mut self, tx: &mut Tx) {
        if self.file_action_busy {
            return;
        }
        let Some(id) = self.selected_doc_id else {
            return;
        };
        let suggested = self
            .selected_document_item()
            .and_then(|d| d.original_file_name.clone())
            .unwrap_or_else(|| format!("paperless-dokument-{id}.pdf"));

        let options = FileDialogOptions {
            title: "Dokument speichern unter".into(),
            file_name: Some(suggested.clone()),
            ..FileDialogOptions::default()
        };

        tx.pick_save_file(options, move |s: &mut State, result, _: &mut Tx| {
            let dest = match result {
                Ok(Some(handle)) => handle,
                Ok(None) => {
                    s.file_action_status = Some("Speichern abgebrochen.".to_string());
                    return;
                }
                Err(err) => {
                    s.file_action_status =
                        Some(format!("Speichern-Dialog nicht verfügbar: {err}"));
                    return;
                }
            };

            let cfg = s.server_config();
            let Some(app_handle) = s.app_handle.clone() else {
                s.file_action_status = Some(format!("Gespeichert: {} (Headless).", dest.name()));
                return;
            };

            s.file_action_busy = true;
            s.file_action_status = Some(format!("Lade {} herunter…", dest.name()));
            let dest_name = dest.name().to_string();

            if let Err(err) = rune::task::spawn("paperless-doc-save", move || {
                let res = api::download_document_file(&cfg, id, false, Some(&suggested))
                    .and_then(|file| {
                        dest.write_bytes(&file.bytes)
                            .map_err(|e| format!("Schreiben fehlgeschlagen: {e}"))
                    });
                app_handle.update(move |s: &mut State, _: &mut Tx| {
                    s.file_action_busy = false;
                    match res {
                        Ok(()) => {
                            s.file_action_status = Some(format!("Gespeichert: {dest_name}"));
                        }
                        Err(err) => {
                            s.file_action_status = Some(err);
                        }
                    }
                });
            }) {
                s.file_action_busy = false;
                s.file_action_status = Some(format!("Download-Task fehlgeschlagen: {err}"));
            }
        });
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
        let mut image_jobs: Vec<(u64, FileHandle)> = Vec::new();
        for handle in handles {
            let name = handle.name().to_string();
            let mime = api::guess_mime(&name, handle.mime());
            let size_bytes = handle.size();
            let id = self.next_doc_id;
            self.next_doc_id += 1;
            if mime.starts_with("image/") {
                image_jobs.push((id, handle.clone()));
            }
            self.queue.push(QueuedDocument {
                id,
                handle,
                name,
                mime,
                size_bytes,
                status: QueueStatus::Ready,
            });
        }
        if !image_jobs.is_empty() {
            if let Some(app_handle) = self.app_handle.clone() {
                let _ = rune::task::spawn("paperless-queue-thumbs", move || {
                    for (qid, file) in image_jobs {
                        if let Ok(bytes) = file.read_bytes()
                            && !bytes.is_empty()
                        {
                            app_handle.update(move |s: &mut State, _: &mut Tx| {
                                let img = s
                                    .ensure_image_cache()
                                    .load(Arc::<[u8]>::from(bytes));
                                s.queue_previews.insert(qid, img);
                            });
                        }
                    }
                });
            } else {
                for (qid, file) in image_jobs {
                    if let Ok(bytes) = file.read_bytes()
                        && !bytes.is_empty()
                    {
                        let img = self.ensure_image_cache().load(Arc::<[u8]>::from(bytes));
                        self.queue_previews.insert(qid, img);
                    }
                }
            }
        }
        if count == 1 {
            self.status_message = "1 Dokument zur Warteschlange hinzugefügt.".to_string();
        } else if count > 1 {
            self.status_message = format!("{count} Dokumente zur Warteschlange hinzugefügt.");
        }
    }

    pub fn open_document_lightbox(&mut self, doc_id: u64) {
        let Some(thumb) = self.thumbnails.get(&doc_id).cloned() else {
            return;
        };
        let (title, is_image_doc, subtitle) = self
            .documents
            .iter()
            .find(|d| d.id == doc_id)
            .or_else(|| self.selected_detail.as_ref().map(|d| &d.item).filter(|d| d.id == doc_id))
            .map(|d| {
                let is_img = d
                    .mime_type
                    .as_deref()
                    .is_some_and(|m| m.starts_with("image/"));
                let sub = d.original_file_name.clone();
                (d.title.clone(), is_img, sub)
            })
            .unwrap_or_else(|| (format!("Dokument #{doc_id}"), false, None));

        self.lightbox = Some(ImageLightbox::new(
            title,
            subtitle,
            thumb,
            is_image_doc && self.app_handle.is_some(),
            Some(doc_id),
        ));

        // For raster image documents, seamlessly upgrade thumbnail to full-resolution original.
        if is_image_doc
            && let Some(app_handle) = self.app_handle.clone()
        {
            let cfg = self.server_config();
            let _ = rune::task::spawn("paperless-lightbox-full", move || {
                let res = api::download_document_file(&cfg, doc_id, true, None);
                app_handle.update(move |s: &mut State, _: &mut Tx| {
                    let is_same = s
                        .lightbox
                        .as_ref()
                        .is_some_and(|lb| lb.doc_id == Some(doc_id));
                    if !is_same {
                        return;
                    }
                    let full_img = match res {
                        Ok(file) if !file.bytes.is_empty() => Some(
                            s.ensure_image_cache()
                                .load(Arc::<[u8]>::from(file.bytes)),
                        ),
                        _ => None,
                    };
                    if let Some(lb) = s.lightbox.as_mut() {
                        lb.loading_full = false;
                        if let Some(img) = full_img {
                            lb.image = img;
                        }
                    }
                });
            });
        }
    }

    pub fn open_queue_image_lightbox(&mut self, queue_id: u64) {
        let Some(doc) = self.queue.iter().find(|d| d.id == queue_id).cloned() else {
            return;
        };
        if !doc.mime.starts_with("image/") {
            return;
        }
        let img = if let Some(cached) = self.queue_previews.get(&queue_id).cloned() {
            cached
        } else if let Ok(bytes) = doc.handle.read_bytes()
            && !bytes.is_empty()
        {
            let loaded = self.ensure_image_cache().load(Arc::<[u8]>::from(bytes));
            self.queue_previews.insert(queue_id, loaded.clone());
            loaded
        } else {
            return;
        };

        self.lightbox = Some(ImageLightbox::new(
            doc.name,
            Some(format_bytes(doc.size_bytes)),
            img,
            false,
            None,
        ));
    }

    pub fn close_lightbox(&mut self) {
        self.lightbox = None;
    }

    pub fn observe_lightbox_stage(&mut self, rect: [f32; 4], tx: &mut Tx) {
        let Some(lb) = self.lightbox.as_mut() else {
            tx.live_only();
            return;
        };
        let next = [rect[2], rect[3]];
        if !next[0].is_finite() || !next[1].is_finite() || next[0] <= 1.0 || next[1] <= 1.0 {
            tx.live_only();
            return;
        }
        if (lb.stage_size[0] - next[0]).abs() <= 0.5 && (lb.stage_size[1] - next[1]).abs() <= 0.5 {
            tx.live_only();
            return;
        }
        lb.stage_size = next;
        lb.pan = lb.clamp_pan_for(next, lb.zoom, lb.pan);
        lb.pan_live.set(lb.pan);
    }

    pub fn zoom_lightbox_in(&mut self) {
        if let Some(lb) = self.lightbox.as_mut() {
            let stage = lb.effective_stage_size([380.0, 620.0]);
            lb.zoom_at(lb.zoom * LIGHTBOX_STEP_FACTOR, [stage[0] * 0.5, stage[1] * 0.5]);
        }
    }

    pub fn zoom_lightbox_out(&mut self) {
        if let Some(lb) = self.lightbox.as_mut() {
            let stage = lb.effective_stage_size([380.0, 620.0]);
            let next = lb.zoom / LIGHTBOX_STEP_FACTOR;
            if next <= 1.05 {
                lb.reset_zoom();
            } else {
                lb.zoom_at(next, [stage[0] * 0.5, stage[1] * 0.5]);
            }
        }
    }

    pub fn reset_lightbox_zoom(&mut self) {
        if let Some(lb) = self.lightbox.as_mut() {
            lb.reset_zoom();
        }
    }

    pub fn handle_lightbox_magnify(&mut self, ev: MagnifyEvent, tx: &mut Tx) -> bool {
        let Some(lb) = self.lightbox.as_mut() else {
            return false;
        };
        lb.last_tap = None;
        if !ev.delta.is_finite() || !ev.x.is_finite() || !ev.y.is_finite() || ev.delta == 0.0 {
            tx.live_only();
            return true;
        }
        let factor = if ev.wheel {
            (ev.delta * 2.0).clamp(-0.35, 0.35).exp()
        } else {
            (1.0 + ev.delta).clamp(0.5, 2.0)
        };
        let prev_zoom = lb.zoom;
        let prev_pan = lb.pan;
        lb.zoom_at(lb.zoom * factor, [ev.x, ev.y]);
        if (lb.zoom - prev_zoom).abs() < 1e-5 && lb.pan == prev_pan {
            tx.live_only();
        } else {
            tx.instant();
        }
        true
    }

    pub fn handle_lightbox_wheel(&mut self, ev: WheelEvent, tx: &mut Tx) -> bool {
        let Some(lb) = self.lightbox.as_mut() else {
            return false;
        };
        lb.last_tap = None;
        if ev.touch {
            if ev.dx.is_finite()
                && ev.dy.is_finite()
                && (ev.dx != 0.0 || ev.dy != 0.0)
                && lb.is_zoomed()
            {
                lb.pan_by([ev.dx, ev.dy]);
            }
            tx.live_only();
            return true;
        }
        let zoom_gesture = ((ev.mods.ctrl || ev.mods.cmd) && !ev.mods.alt) || !ev.precise;
        if zoom_gesture {
            if !ev.dy.is_finite() || !ev.x.is_finite() || !ev.y.is_finite() || ev.dy == 0.0 {
                tx.live_only();
                return true;
            }
            let factor = (ev.dy.clamp(-30.0, 30.0) / 100.0).exp();
            lb.zoom_at(lb.zoom * factor, [ev.x, ev.y]);
            tx.instant();
        } else if lb.is_zoomed() && ev.dx.is_finite() && ev.dy.is_finite() {
            lb.pan_by([ev.dx, ev.dy]);
            tx.live_only();
        } else {
            tx.live_only();
        }
        true
    }

    pub fn handle_lightbox_drag(&mut self, d: &mut Drag, tx: &mut Tx) {
        let Some(lb) = self.lightbox.as_mut() else {
            return;
        };
        let at = [d.x, d.y];
        match d.phase {
            Phase::Down => {
                if at[0].is_finite() && at[1].is_finite() {
                    lb.drag_origin = Some(at);
                    lb.drag_last = Some(at);
                    lb.drag_moved = false;
                }
                tx.live_only();
            }
            Phase::Move => {
                if !at[0].is_finite() || !at[1].is_finite() {
                    tx.live_only();
                    return;
                }
                if let Some(origin) = lb.drag_origin
                    && (at[0] - origin[0]).hypot(at[1] - origin[1]) > 6.0
                {
                    lb.drag_moved = true;
                    lb.last_tap = None;
                }
                if let Some(last) = lb.drag_last {
                    let dx = at[0] - last[0];
                    let dy = at[1] - last[1];
                    lb.drag_last = Some(at);
                    if lb.is_zoomed() && (dx != 0.0 || dy != 0.0) {
                        lb.pan_by([dx, dy]);
                    }
                } else {
                    lb.drag_last = Some(at);
                }
                tx.live_only();
            }
            Phase::Up => {
                let moved = lb.drag_moved;
                lb.drag_origin = None;
                lb.drag_last = None;
                lb.drag_moved = false;
                if d.cancelled() || moved || !at[0].is_finite() || !at[1].is_finite() {
                    lb.last_tap = None;
                    tx.live_only();
                    return;
                }
                let now = if d.time.is_finite() && d.time > 0.0 {
                    d.time
                } else {
                    tx.clock()
                };
                let is_double_tap = lb.last_tap.is_some_and(|(prev_t, prev_pos)| {
                    let dt = now - prev_t;
                    (0.0..=LIGHTBOX_DOUBLE_TAP_WINDOW_SECS).contains(&dt)
                        && (at[0] - prev_pos[0]).hypot(at[1] - prev_pos[1])
                            <= LIGHTBOX_DOUBLE_TAP_SLOP
                });
                if is_double_tap {
                    lb.last_tap = None;
                    if lb.zoom > 1.05 {
                        lb.reset_zoom();
                    } else {
                        lb.zoom_at(LIGHTBOX_DOUBLE_TAP_ZOOM, at);
                    }
                    tx.instant();
                } else {
                    lb.last_tap = Some((now, at));
                    tx.live_only();
                }
            }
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

    pub fn start_camera_capture(&mut self, tx: &mut Tx) {
        if cfg!(target_os = "android") {
            match tx.open_url(CAMERA_CAPTURE_URL) {
                Ok(()) => {
                    self.status_message =
                        "Kamera geöffnet – Fotos werden nicht in der Galerie gespeichert."
                            .to_string();
                }
                Err(err) => {
                    self.status_message = format!("Kamera konnte nicht gestartet werden: {err}");
                }
            }
        } else {
            self.status_message =
                "Direkte Mehrfach-Kamera ist auf Android verfügbar (Desktop: Drag & Drop oder Dateien wählen)."
                    .to_string();
        }
    }

    pub fn handle_shared_content(&mut self, shared: &SharedContent, tx: &mut Tx) {
        self.tab = ActiveTab::Send;

        if shared.subject.as_deref() == Some(CAMERA_EPHEMERAL_SUBJECT) {
            self.ingest_ephemeral_camera_files(shared.files.clone(), tx);
            return;
        }

        if let Some(subj) = shared.subject.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && self.doc_title.text.trim().is_empty()
        {
            self.doc_title = TextEdit::new(subj);
        }

        if !shared.files.is_empty() {
            let count = shared.files.len();
            self.enqueue_handles(shared.files.clone());
            self.status_message = if count == 1 {
                "1 geteilte Datei bereit zum Senden an Paperless-AI.".to_string()
            } else {
                format!("{count} geteilte Dateien bereit zum Senden an Paperless-AI.")
            };
        } else if let Some(txt) = shared.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let name = shared
                .subject
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("{}.txt", sanitize_filename(s, 0).trim_end_matches(".pdf")))
                .unwrap_or_else(|| "geteilte-notiz.txt".to_string());
            let handle =
                FileHandle::from_bytes(name, txt.as_bytes().to_vec()).with_mime("text/plain");
            self.enqueue_handles(vec![handle]);
            self.status_message = "Geteilter Text als Notiz bereit zum Senden.".to_string();
        }
    }

    fn ingest_ephemeral_camera_files(&mut self, files: Vec<FileHandle>, tx: &mut Tx) {
        if files.is_empty() {
            let _ = tx.open_url(CAMERA_CLEANUP_URL);
            return;
        }

        let Some(handle) = self.app_handle.clone() else {
            let mut in_mem = Vec::with_capacity(files.len());
            for (idx, file) in files.into_iter().enumerate() {
                if let Ok(bytes) = file.read_bytes()
                    && !bytes.is_empty()
                {
                    let name = clean_camera_filename(file.name(), idx + 1);
                    in_mem.push(FileHandle::from_bytes(name, bytes).with_mime("image/jpeg"));
                }
            }
            let count = in_mem.len();
            self.enqueue_handles(in_mem);
            self.status_message = format!(
                "{count} Kamera-Seite(n) nur im Arbeitsspeicher bereit (nicht auf dem Handy gespeichert)."
            );
            let _ = tx.open_url(CAMERA_CLEANUP_URL);
            return;
        };

        self.status_message =
            format!("Lese {} Kamera-Seite(n) in den Arbeitsspeicher…", files.len());

        let _ = rune::task::spawn("paperless-camera-ingest", move || {
            let mut in_mem = Vec::with_capacity(files.len());
            let mut failed = 0usize;
            for (idx, file) in files.into_iter().enumerate() {
                match file.read_bytes() {
                    Ok(bytes) if !bytes.is_empty() => {
                        let name = clean_camera_filename(file.name(), idx + 1);
                        in_mem.push(FileHandle::from_bytes(name, bytes).with_mime("image/jpeg"));
                    }
                    _ => failed += 1,
                }
            }

            handle.update(move |s: &mut State, tx: &mut Tx| {
                // Immediately wipe temporary Android cache files now that bytes live only in RAM.
                let _ = tx.open_url(CAMERA_CLEANUP_URL);

                let count = in_mem.len();
                if count > 0 {
                    s.enqueue_handles(in_mem);
                    s.status_message = if failed == 0 {
                        if count == 1 {
                            "1 Kamera-Seite im Arbeitsspeicher bereit (nicht auf dem Handy gespeichert).".to_string()
                        } else {
                            format!("{count} Kamera-Seiten im Arbeitsspeicher bereit (nicht auf dem Handy gespeichert).")
                        }
                    } else {
                        format!(
                            "{count} Kamera-Seite(n) übernommen, {failed} konnten nicht gelesen werden."
                        )
                    };
                } else {
                    s.status_message = "Kamera-Aufnahmen konnten nicht gelesen werden.".to_string();
                }
            });
        });
    }

    pub fn toggle_upload_preset(&mut self, idx: usize) {
        let Some(preset) = UPLOAD_PRESETS.get(idx) else {
            return;
        };
        if self.active_preset == Some(idx) {
            self.active_preset = None;
            self.doc_tags = TextEdit::new(self.default_tags.text.clone());
            self.doc_prompt = TextEdit::new("");
            self.status_message = "Vorlage entfernt.".to_string();
        } else {
            self.active_preset = Some(idx);
            self.doc_tags = TextEdit::new(preset.tags);
            self.doc_prompt = TextEdit::new(preset.prompt);
            self.run_ai_analysis = true;
            self.status_message = format!("Vorlage „{}“ aktiv (Tags & KI-Hinweis gesetzt).", preset.label);
        }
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
        self.queue_previews.remove(&id);
    }

    pub fn clear_finished(&mut self) {
        let finished_ids: Vec<u64> = self
            .queue
            .iter()
            .filter(|doc| doc.status.is_finished())
            .map(|doc| doc.id)
            .collect();
        for id in finished_ids {
            self.queue_previews.remove(&id);
        }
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

    pub fn show_upload_confirmation(
        &mut self,
        kind: UploadNoticeKind,
        title: String,
        detail: String,
        uploaded_doc_id: Option<u64>,
    ) {
        let id = self.next_confirmation_id;
        self.next_confirmation_id += 1;
        self.upload_confirmation = Some(UploadConfirmation {
            id,
            kind,
            title,
            detail,
            uploaded_doc_id,
        });

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("paperless-upload-toast-timer", move || {
                std::thread::sleep(Duration::from_secs(7));
                handle.update(move |s: &mut State, _: &mut Tx| {
                    if s.upload_confirmation.as_ref().is_some_and(|c| c.id == id) {
                        s.upload_confirmation = None;
                    }
                });
            });
        }
    }

    pub fn dismiss_upload_confirmation(&mut self) {
        self.upload_confirmation = None;
    }

    pub fn open_uploaded_documents(&mut self) {
        let doc_id = self
            .upload_confirmation
            .as_ref()
            .and_then(|c| c.uploaded_doc_id);
        self.upload_confirmation = None;
        self.docs_dirty = true;
        self.open_documents_tab();
        if let Some(id) = doc_id
            && self.documents.iter().any(|d| d.id == id)
        {
            self.select_document(id);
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

        self.upload_confirmation = None;
        let opts = self.upload_options();
        let Some(handle) = self.app_handle.clone() else {
            let total = jobs.len();
            let mut last_doc_id = None;
            let mut first_name = None;
            for (id, _, name, _) in jobs {
                if first_name.is_none() {
                    first_name = Some(name.clone());
                }
                let doc_id = 100 + id;
                last_doc_id = Some(doc_id);
                self.apply_upload_result(
                    id,
                    Ok(UploadItemResult {
                        filename: name,
                        status: "stored".into(),
                        document_id: Some(doc_id),
                        reason: None,
                    }),
                );
            }
            let title = if total == 1 {
                "Dokument erfolgreich hochgeladen".to_string()
            } else {
                format!("{total} Dokumente erfolgreich hochgeladen")
            };
            let detail = if total == 1 {
                format!(
                    "{} wurde an Paperless-AI übertragen.",
                    first_name.unwrap_or_else(|| "Dokument".into())
                )
            } else {
                format!("Alle {total} Dokumente wurden an Paperless-AI übertragen.")
            };
            self.status_message = "Upload simuliert (Headless).".to_string();
            self.show_upload_confirmation(
                UploadNoticeKind::Success,
                title,
                detail,
                if total == 1 { last_doc_id } else { None },
            );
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
            let mut last_doc_id: Option<u64> = None;
            let mut first_ok_name: Option<String> = None;
            let mut first_error: Option<String> = None;

            for (doc_id, file_handle, name, mime) in jobs {
                handle.update(move |s: &mut State, _: &mut Tx| {
                    if let Some(item) = s.queue.iter_mut().find(|d| d.id == doc_id) {
                        item.status = QueueStatus::Uploading;
                    }
                });

                let item_name = name.clone();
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
                    Ok(res) if res.status != "failed" && res.status != "rejected" => {
                        ok_count += 1;
                        if first_ok_name.is_none() {
                            first_ok_name = Some(res.filename.clone());
                        }
                        if res.document_id.is_some() {
                            last_doc_id = res.document_id;
                        }
                    }
                    Ok(res) => {
                        fail_count += 1;
                        if first_error.is_none() {
                            first_error = Some(format!(
                                "{}: {}",
                                res.filename,
                                res.reason.clone().unwrap_or_else(|| res.status.clone())
                            ));
                        }
                    }
                    Err(err) => {
                        fail_count += 1;
                        if first_error.is_none() {
                            first_error = Some(format!("{item_name}: {err}"));
                        }
                    }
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

            let (kind, title, detail) = if fail_count == 0 {
                let title = if ok_count == 1 {
                    "Dokument erfolgreich hochgeladen".to_string()
                } else {
                    format!("{ok_count} Dokumente erfolgreich hochgeladen")
                };
                let detail = if ok_count == 1 {
                    let id_suffix = last_doc_id
                        .map(|n| format!(" (#{n})"))
                        .unwrap_or_default();
                    format!(
                        "{}{id_suffix} wurde in Paperless-AI gespeichert.",
                        first_ok_name.unwrap_or_else(|| "Dokument".into())
                    )
                } else {
                    format!("Alle {ok_count} Dateien wurden erfolgreich an Paperless-AI übertragen.")
                };
                (UploadNoticeKind::Success, title, detail)
            } else if ok_count > 0 {
                (
                    UploadNoticeKind::Partial,
                    format!("{ok_count} von {total} Dokumenten hochgeladen"),
                    format!("{fail_count} fehlgeschlagen – Details siehe Warteschlange."),
                )
            } else {
                (
                    UploadNoticeKind::Error,
                    "Upload fehlgeschlagen".to_string(),
                    first_error.unwrap_or_else(|| {
                        format!("{fail_count} Dokument(e) konnten nicht gesendet werden.")
                    }),
                )
            };

            let note = Notification::new(format!("upload-{stamp}"), "Paperless-AI Upload")
                .body(summary.clone())
                .group(NOTIFY_GROUP)
                .expires_after(Duration::from_secs(6));
            let _ = rune_notify::post(&note);

            let single_doc_id = if ok_count == 1 { last_doc_id } else { None };
            handle.update(move |s: &mut State, _: &mut Tx| {
                s.uploading = false;
                if ok_count > 0 {
                    s.docs_dirty = true;
                }
                s.status_message = summary;
                s.show_upload_confirmation(kind, title, detail, single_doc_id);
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

fn clean_camera_filename(raw: &str, page: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "file" {
        format!("Kamera-Scan_Seite_{page}.jpg")
    } else if trimmed.to_ascii_lowercase().ends_with(".jpg")
        || trimmed.to_ascii_lowercase().ends_with(".jpeg")
    {
        trimmed.to_string()
    } else {
        format!("{trimmed}.jpg")
    }
}

fn sanitize_filename(name: &str, id: u64) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        format!("document-{id}.pdf")
    } else {
        trimmed.to_string()
    }
}

#[cfg(not(target_os = "android"))]
fn open_path_with_os(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
