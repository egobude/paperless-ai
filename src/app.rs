//! Shared entry point for Windows/Linux Desktop (`src/main.rs`) and Android (`rune::android_main!`).

use std::sync::{Arc, Mutex};

use rune::prefs::Prefs;
use rune::{App, AppSpec, ColorScheme, FileHandle, Key, KeyEvent, SharedContent, Tx};
#[cfg(not(target_os = "android"))]
use rune::{MenuItem, Shortcut, Titlebar, WindowPlacement};
use rune_notify::Identity;

use crate::api::{ChatRole, DocumentDetail, DocumentItem, MetadataCatalog, NamedItem, RagSource};
#[cfg(not(target_os = "android"))]
use crate::state::load_placement;
use crate::state::{
    APP_ID, APP_NAME, ActiveTab, ChatMessage, ChatScope, ConnectionBanner, QueueStatus, State,
};
use crate::view;

const DEMO_DOC_THUMB_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="420" viewBox="0 0 320 420">
  <rect width="320" height="420" rx="10" fill="#f8fafc"/>
  <rect x="24" y="24" width="120" height="18" rx="4" fill="#16a34a"/>
  <rect x="216" y="26" width="80" height="12" rx="3" fill="#cbd5e1"/>
  <rect x="24" y="64" width="272" height="14" rx="3" fill="#1e293b"/>
  <rect x="24" y="90" width="210" height="10" rx="3" fill="#64748b"/>
  <rect x="24" y="122" width="272" height="1" fill="#e2e8f0"/>
  <rect x="24" y="140" width="250" height="9" rx="3" fill="#94a3b8"/>
  <rect x="24" y="158" width="268" height="9" rx="3" fill="#94a3b8"/>
  <rect x="24" y="176" width="220" height="9" rx="3" fill="#94a3b8"/>
  <rect x="24" y="212" width="272" height="72" rx="8" fill="#f1f5f9" stroke="#cbd5e1"/>
  <rect x="40" y="228" width="120" height="10" rx="3" fill="#334155"/>
  <rect x="200" y="228" width="80" height="10" rx="3" fill="#16a34a"/>
  <rect x="40" y="250" width="150" height="9" rx="3" fill="#64748b"/>
  <rect x="24" y="308" width="260" height="9" rx="3" fill="#94a3b8"/>
  <rect x="24" y="326" width="230" height="9" rx="3" fill="#94a3b8"/>
  <rect x="24" y="344" width="190" height="9" rx="3" fill="#94a3b8"/>
</svg>"##;

fn populate_demo_documents(s: &mut State, select_first: bool) {
    s.tab = ActiveTab::Documents;
    s.appearance = ColorScheme::Dark;
    s.accent_idx = 4;
    s.server_url = rune::TextEdit::new("http://192.168.178.67:30226");
    s.api_key = rune::TextEdit::new("pai_demo_key_12345");
    s.connection = ConnectionBanner::Connected {
        version: "4.6.0".into(),
        authenticated: true,
        archive_mode: "builtin".into(),
    };

    let mut meta = MetadataCatalog::default();
    meta.tags.insert(
        1,
        NamedItem {
            id: 1,
            name: "Steuer".into(),
            color: Some("#2ea043".into()),
        },
    );
    meta.tags.insert(
        2,
        NamedItem {
            id: 2,
            name: "Energie".into(),
            color: Some("#d29922".into()),
        },
    );
    meta.tags.insert(
        3,
        NamedItem {
            id: 3,
            name: "Garantie".into(),
            color: Some("#388bfd".into()),
        },
    );
    meta.correspondents.insert(
        10,
        NamedItem {
            id: 10,
            name: "Stadtwerke Münster".into(),
            color: None,
        },
    );
    meta.correspondents.insert(
        11,
        NamedItem {
            id: 11,
            name: "Finanzamt".into(),
            color: None,
        },
    );
    meta.document_types.insert(
        20,
        NamedItem {
            id: 20,
            name: "Rechnung".into(),
            color: None,
        },
    );
    meta.document_types.insert(
        21,
        NamedItem {
            id: 21,
            name: "Bescheid".into(),
            color: None,
        },
    );
    s.metadata = meta;
    s.metadata_loaded = true;

    let doc1 = DocumentItem {
        id: 128,
        title: "Stromrechnung Jahresabrechnung 2026".into(),
        created: Some("2026-03-14".into()),
        added: Some("2026-03-15".into()),
        modified: Some("2026-03-15".into()),
        correspondent: Some(10),
        document_type: Some(20),
        tags: vec![1, 2],
        original_file_name: Some("Stromrechnung_2026.pdf".into()),
        mime_type: Some("application/pdf".into()),
        page_count: Some(2),
        status: Some("processed".into()),
        snippet: None,
    };
    let doc2 = DocumentItem {
        id: 127,
        title: "Einkommensteuerbescheid 2025".into(),
        created: Some("2026-02-28".into()),
        added: Some("2026-03-01".into()),
        modified: Some("2026-03-01".into()),
        correspondent: Some(11),
        document_type: Some(21),
        tags: vec![1],
        original_file_name: Some("Steuerbescheid_2025.pdf".into()),
        mime_type: Some("application/pdf".into()),
        page_count: Some(4),
        status: Some("processed".into()),
        snippet: None,
    };
    let doc3 = DocumentItem {
        id: 126,
        title: "Quittung Kaffeevollautomat".into(),
        created: Some("2026-01-19".into()),
        added: Some("2026-01-20".into()),
        modified: Some("2026-01-20".into()),
        correspondent: None,
        document_type: Some(20),
        tags: vec![3],
        original_file_name: Some("Quittung_Scan.jpg".into()),
        mime_type: Some("image/jpeg".into()),
        page_count: Some(1),
        status: Some("processed".into()),
        snippet: None,
    };

    s.documents = vec![doc1.clone(), doc2, doc3];
    s.docs_total = Some(3);
    s.docs_loaded_once = true;

    let thumb = s.cache_thumbnail_bytes(128, DEMO_DOC_THUMB_SVG.to_vec());
    let _ = thumb.wait();

    if select_first {
        s.selected_doc_id = Some(128);
        s.selected_detail = Some(DocumentDetail {
            item: doc1,
            content: "Stadtwerke Münster GmbH\nJahresabrechnung Strom 01.01.2025 – 31.12.2025\n\nVerbrauch: 2.840 kWh\nAbschlagszahlungen: 960,00 EUR\nGuthaben: 42,80 EUR\n\nDas Guthaben wird bis zum 31.03.2026 auf Ihr hinterlegtes Konto erstattet.".into(),
            url: "/documents/128".into(),
            has_archive: true,
            note_count: Some(0),
        });
    }
}

fn populate_demo_chat(s: &mut State) {
    populate_demo_documents(s, false);
    s.tab = ActiveTab::Chat;
    s.chat_scope = ChatScope::Archive;
    s.chat_messages = vec![
        ChatMessage {
            id: 1,
            role: ChatRole::User,
            content: "Wie hoch war mein Strom-Guthaben 2026 und wann wird es ausgezahlt?".into(),
            sources: Vec::new(),
            model: None,
            streaming: false,
            error: None,
        },
        ChatMessage {
            id: 2,
            role: ChatRole::Assistant,
            content: "Laut der Jahresabrechnung der Stadtwerke Münster [1] beträgt dein Guthaben 42,80 EUR bei einem Jahresverbrauch von 2.840 kWh (Abschlagszahlungen: 960,00 EUR).\n\nDas Guthaben wird bis zum 31.03.2026 automatisch auf dein hinterlegtes Konto erstattet.".into(),
            sources: vec![RagSource {
                n: 1,
                document_id: 128,
                title: "Stromrechnung Jahresabrechnung 2026".into(),
                correspondent: Some("Stadtwerke Münster".into()),
                created: Some("2026-03-14".into()),
                snippet: "Guthaben: 42,80 EUR".into(),
                url: "/documents/128".into(),
            }],
            model: Some("gpt-4o-mini".into()),
            streaming: false,
            error: None,
        },
    ];
    s.next_chat_id = 3;
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Some(lb) = &s.lightbox {
        let zoomed = lb.is_zoomed();
        match ev.key {
            Key::Escape => {
                if zoomed {
                    s.reset_lightbox_zoom();
                } else {
                    s.close_lightbox();
                }
                return true;
            }
            Key::Command('+') | Key::Command('=') => {
                s.zoom_lightbox_in();
                return true;
            }
            Key::Command('-') => {
                s.zoom_lightbox_out();
                return true;
            }
            Key::Command('0') => {
                s.reset_lightbox_zoom();
                return true;
            }
            _ => {}
        }
    }
    match ev.key {
        Key::Command('o') => view::pick_documents(tx),
        Key::Command('d') => s.open_documents_tab(),
        Key::Command('k') => s.open_chat_tab(),
        Key::Command('r') if s.tab == ActiveTab::Documents => s.load_documents(false),
        Key::Command('q') => tx.quit(),
        Key::Command('m') => tx.minimize(),
        Key::Function(11) => tx.toggle_full_screen(),
        Key::Command(',') => s.tab = ActiveTab::Settings,
        _ => return false,
    }
    true
}

#[cfg(not(target_os = "android"))]
fn on_placement(s: &mut State, placement: WindowPlacement, _tx: &mut Tx) -> bool {
    s.record_placement(placement);
    false
}

#[cfg(not(target_os = "android"))]
fn with_shortcut(item: MenuItem<State>, accel: &str) -> MenuItem<State> {
    match accel.parse::<Shortcut>() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}

#[cfg(not(target_os = "android"))]
fn desktop_menu_items() -> Vec<MenuItem<State>> {
    vec![
        with_shortcut(
            MenuItem::new("Dokumente auswählen…", |_: &mut State, tx: &mut Tx| {
                view::pick_documents(tx);
            })
            .id("file-open")
            .menu("Datei"),
            "mod+o",
        ),
        MenuItem::new("An Paperless-AI senden", |s: &mut State, _: &mut Tx| {
            s.start_upload();
        })
        .id("file-send")
        .menu("Datei"),
        with_shortcut(
            MenuItem::new("Dokumente anzeigen", |s: &mut State, _: &mut Tx| {
                s.open_documents_tab();
            })
            .id("file-docs")
            .menu("Datei"),
            "mod+d",
        ),
        with_shortcut(
            MenuItem::new("KI-Chat öffnen", |s: &mut State, _: &mut Tx| {
                s.open_chat_tab();
            })
            .id("file-chat")
            .menu("Datei"),
            "mod+k",
        ),
        with_shortcut(
            MenuItem::new("Dokumente aktualisieren", |s: &mut State, _: &mut Tx| {
                s.tab = ActiveTab::Documents;
                s.load_documents(false);
            })
            .id("file-docs-refresh")
            .menu("Datei"),
            "mod+r",
        ),
        MenuItem::separator().menu("Datei"),
        with_shortcut(
            MenuItem::new("Einstellungen", |s: &mut State, _: &mut Tx| {
                s.tab = ActiveTab::Settings;
            })
            .id("file-settings")
            .menu("Datei"),
            "mod+,",
        ),
        with_shortcut(
            MenuItem::new("Beenden", |_: &mut State, tx: &mut Tx| {
                tx.quit();
            })
            .id("file-quit")
            .menu("Datei"),
            "mod+q",
        ),
        with_shortcut(
            MenuItem::new("Minimieren", |_: &mut State, tx: &mut Tx| {
                tx.minimize();
            })
            .id("window-min")
            .menu("Fenster"),
            "mod+m",
        ),
        MenuItem::new("Maximieren / Wiederherstellen", |_: &mut State, tx: &mut Tx| {
            tx.toggle_maximized();
        })
        .id("window-max")
        .menu("Fenster"),
        MenuItem::new("Vollbild umschalten", |_: &mut State, tx: &mut Tx| {
            tx.toggle_full_screen();
        })
        .id("window-fs")
        .menu("Fenster"),
    ]
}

pub fn start() {
    let headless = rune::is_headless();
    rune::set_app_id(APP_ID);

    if !headless {
        let _ = rune::set_app_icon(include_bytes!("../assets/paperless-ai.png").to_vec());
        let identity = Identity::new(APP_ID, APP_NAME).icon_name("paperless-ai");
        let _ = rune_notify::register(&identity);
        rune_notify::prepare();
    }

    let prefs = if headless {
        Prefs::memory()
    } else {
        Prefs::open(APP_ID)
    };
    #[cfg(not(target_os = "android"))]
    let saved_placement = load_placement(&prefs);
    let use_creds = !headless;
    let initial = State::from_prefs(Arc::new(Mutex::new(prefs)), use_creds);
    let initial_scheme = initial.appearance;
    let prefs_arc = Arc::clone(&initial.prefs);

    let initial_size = if cfg!(target_os = "android") {
        (412.0, 820.0)
    } else {
        (980.0, 680.0)
    };
    let min_size = if cfg!(target_os = "android") {
        Some((360.0, 560.0))
    } else {
        Some((720.0, 520.0))
    };

    let spec = AppSpec::<State> {
        min_size,
        setup: Some(|s: &mut State, waker| {
            s.set_waker(waker);
            if !rune::is_headless() {
                s.auto_connect_on_startup();
            }
        }),
        on_key: Some(on_key),
        scenes: &[
            ("default", |_| {}),
            ("chat-dark", populate_demo_chat),
            ("docs-dark", |s| populate_demo_documents(s, true)),
            ("lightbox-dark", |s| {
                populate_demo_documents(s, true);
                s.open_document_lightbox(128);
            }),
            ("docs-list", |s| populate_demo_documents(s, false)),
            ("send-ready", |s| {
                s.appearance = ColorScheme::Dark;
                s.accent_idx = 4;
                s.server_url = rune::TextEdit::new("http://192.168.178.67:30226");
                s.api_key = rune::TextEdit::new("pai_demo_key_12345");
                s.connection = ConnectionBanner::Connected {
                    version: "4.6.0".into(),
                    authenticated: true,
                    archive_mode: "builtin".into(),
                };
                let pdf = FileHandle::from_bytes("Stromrechnung_2026.pdf", b"%PDF-1.4 demo".to_vec())
                    .with_mime("application/pdf");
                let scan = FileHandle::from_bytes("Quittung_Scan.jpg", vec![0u8; 420_000])
                    .with_mime("image/jpeg");
                s.enqueue_handles(vec![pdf, scan]);
                if let Some(first) = s.queue.first_mut() {
                    first.status = QueueStatus::Stored { doc_id: Some(128) };
                }
                s.status_message = "1 Dokument gespeichert, 1 bereit zum Senden.".to_string();
                s.recent_uploads
                    .push("Gespeichert: Stromrechnung_2026.pdf (#128)".into());
            }),
            ("upload-confirmed", |s| {
                s.appearance = ColorScheme::Dark;
                s.accent_idx = 4;
                s.server_url = rune::TextEdit::new("http://192.168.178.67:30226");
                s.api_key = rune::TextEdit::new("pai_demo_key_12345");
                s.connection = ConnectionBanner::Connected {
                    version: "4.6.0".into(),
                    authenticated: true,
                    archive_mode: "builtin".into(),
                };
                let pdf = FileHandle::from_bytes("Stromrechnung_2026.pdf", b"%PDF-1.4 demo".to_vec())
                    .with_mime("application/pdf");
                s.enqueue_handles(vec![pdf]);
                if let Some(first) = s.queue.first_mut() {
                    first.status = QueueStatus::Stored { doc_id: Some(128) };
                }
                s.status_message =
                    "1 von 1 Dokument(en) erfolgreich an Paperless-AI gesendet.".to_string();
                s.recent_uploads
                    .push("Gespeichert: Stromrechnung_2026.pdf (#128)".into());
                s.upload_confirmation = Some(crate::state::UploadConfirmation {
                    id: 1,
                    kind: crate::state::UploadNoticeKind::Success,
                    title: "Dokument erfolgreich hochgeladen".into(),
                    detail: "Stromrechnung_2026.pdf (#128) wurde in Paperless-AI gespeichert."
                        .into(),
                    uploaded_doc_id: Some(128),
                });
            }),
            ("settings-light", |s| {
                s.tab = ActiveTab::Settings;
                s.appearance = ColorScheme::Light;
                s.accent_idx = 0;
                s.server_url = rune::TextEdit::new("http://192.168.178.67:30226");
                s.api_key = rune::TextEdit::new("pai_secret_token");
                s.default_library = rune::TextEdit::new("Privat");
                s.default_tags = rune::TextEdit::new("Eingang, Beleg");
                s.connection = ConnectionBanner::Connected {
                    version: "4.6.0".into(),
                    authenticated: true,
                    archive_mode: "builtin".into(),
                };
                s.status_message = "Verbunden mit Paperless-AI v4.6.0 (builtin).".to_string();
            }),
        ],
        ..AppSpec::new(APP_NAME, initial_size, State::default, view::view)
    };

    #[allow(unused_mut)]
    let mut app = App::new(spec)
        .color_scheme(initial_scheme)
        .on_share(|s: &mut State, shared: SharedContent, tx: &mut Tx| {
            s.handle_shared_content(&shared, tx);
        })
        .on_open_files(|s: &mut State, paths, _| {
            s.tab = ActiveTab::Send;
            s.enqueue_paths(paths);
        });

    #[cfg(not(target_os = "android"))]
    {
        app = app
            .titlebar(Titlebar::new(40.0).controls(false).own_frame(true))
            .on_placement(on_placement);
        if let Some(placement) = saved_placement {
            app = app.window_placement(placement);
        }
        app = desktop_menu_items().into_iter().fold(app, App::menu_item);
    }

    let handle = app.handle();
    let init_handle = handle.clone();

    app.init(move || {
        let mut s = State::from_prefs(Arc::clone(&prefs_arc), use_creds);
        s.app_handle = Some(init_handle.clone());
        s
    })
    .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    #[test]
    fn desktop_layout_renders_sidebar_drop_zone_and_metadata() {
        let mut rt = Runtime::new(State::default(), view::view, (980.0, 680.0), Env::new(true, 2.0));
        rt.frame(0.0);

        assert!(rt.find("desktop-sidebar").is_some());
        assert!(rt.find("drop-zone").is_some());
        assert!(rt.find("doc-title-input").is_some());
        assert!(rt.find("window-minimize").is_some());
        assert!(rt.find("window-maximize").is_some());

        let (x, y) = rt.find("nav-settings").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, ActiveTab::Settings);
        assert!(rt.find("server-url-input").is_some());
    }

    #[test]
    fn mobile_safe_area_and_tab_switching_work() {
        let mut rt = Runtime::new(State::default(), view::view, (390.0, 844.0), Env::new(true, 3.0));
        rt.set_safe_area([36.0, 0.0, 24.0, 0.0]);
        rt.set_keyboard_inset(280.0);
        rt.frame(0.0);

        assert!(rt.find("pick-camera-btn").is_some());
        assert!(rt.find("pick-docs-btn").is_some());
        assert!(rt.find("pick-photos-btn").is_some());
        assert!(rt.find("send-btn").is_some());
        assert!(rt.find("desktop-sidebar").is_none());

        let (x, y) = rt.find("conn-pill").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, ActiveTab::Settings);
        assert!(rt.find("server-url-input").is_some());

        let (fx, fy) = rt.find("server-url-input").unwrap();
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(1.0 / 60.0);
        assert!(rt.has_focus());

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.has_focus());
    }

    #[test]
    fn enqueue_and_headless_upload_updates_queue_and_history() {
        let mut s = State {
            server_url: rune::TextEdit::new("http://127.0.0.1:3000"),
            api_key: rune::TextEdit::new("test-key"),
            ..State::default()
        };
        let handle = FileHandle::from_bytes("beleg.pdf", b"%PDF-1.4".to_vec())
            .with_mime("application/pdf");
        s.enqueue_handles(vec![handle]);
        assert_eq!(s.pending_count(), 1);

        s.start_upload();
        assert_eq!(s.pending_count(), 0);
        assert_eq!(s.finished_count(), 1);
        assert_eq!(s.recent_uploads.len(), 1);
        let conf = s
            .upload_confirmation
            .as_ref()
            .expect("upload confirmation should appear after upload");
        assert_eq!(conf.kind, crate::state::UploadNoticeKind::Success);
        assert!(conf.title.contains("erfolgreich hochgeladen"));

        // Verify confirmation toast renders and actions work in UI (Mobile & Desktop).
        let mut rt = Runtime::new(s, view::view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);
        assert!(rt.find("upload-confirmation-toast").is_some());
        assert!(rt.find("upload-confirm-open-btn").is_some());
        assert!(rt.find("upload-confirm-close-btn").is_some());

        let (ox, oy) = rt.find("upload-confirm-open-btn").unwrap();
        rt.pointer_down(ox, oy);
        rt.pointer_up(ox, oy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, ActiveTab::Documents);
        assert!(rt.state.upload_confirmation.is_none());
        assert!(rt.find("upload-confirmation-toast").is_none());
    }

    #[test]
    fn desktop_documents_tab_lists_and_selects_document() {
        let mut initial = State::default();
        populate_demo_documents(&mut initial, false);
        let mut rt = Runtime::new(initial, view::view, (980.0, 680.0), Env::new(true, 2.0));
        rt.frame(0.0);

        assert!(rt.find("docs-toolbar").is_some());
        assert!(rt.find("doc-tag-filters").is_some());
        assert!(rt.find("doc-item-128").is_some());
        assert!(rt.find("doc-item-127").is_some());

        let (tx, ty) = rt.find("tag-filter-1").unwrap();
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.doc_search.text, "tag:Steuer");

        let (x, y) = rt.find("doc-item-127").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.selected_doc_id, Some(127));
        assert!(rt.find("doc-open-btn").is_some());
        assert!(rt.find("doc-save-btn").is_some());
        assert!(rt.find("doc-web-btn").is_some());
        assert!(rt.find("doc-ocr-card").is_some());
        assert!(rt.find("doc-copy-ocr-btn").is_some());
    }

    #[test]
    fn mobile_documents_tab_navigates_list_to_detail_and_back() {
        let mut initial = State::default();
        populate_demo_documents(&mut initial, false);
        let mut rt = Runtime::new(initial, view::view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);

        assert!(rt.find("mobile-bottom-nav").is_some());
        assert!(rt.find("doc-item-128").is_some());
        assert!(rt.find("doc-back-btn").is_none());

        let (x, y) = rt.find("doc-item-128").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.selected_doc_id, Some(128));
        assert!(rt.find("doc-back-btn").is_some());
        assert!(rt.find("doc-open-btn").is_some());

        let (bx, by) = rt.find("doc-back-btn").unwrap();
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.selected_doc_id, None);
        assert!(rt.find("doc-item-128").is_some());
    }

    #[test]
    fn android_manifest_has_internet_icon_and_rune_activity() {
        let manifest = include_str!("../AndroidManifest.xml");
        assert!(manifest.contains("android.permission.INTERNET"));
        assert!(manifest.contains("android.permission.ACCESS_NETWORK_STATE"));
        assert!(manifest.contains(r#"android:icon="@mipmap/ic_launcher""#));
        assert!(manifest.contains("android.media.action.IMAGE_CAPTURE"));
        assert!(manifest.contains("dev.rune.paperless_ai.PaperlessActivity"));
        assert!(manifest.contains("dev.rune.paperless_ai.CameraCaptureProvider"));
        assert!(manifest.contains("android.intent.action.SEND"));
        assert!(manifest.contains("android.intent.action.SEND_MULTIPLE"));
        assert!(manifest.contains(r#"android:value="paperless_ai""#));
        assert!(manifest.contains(r#"android:usesCleartextTraffic="true""#));
    }

    #[test]
    fn presets_share_intent_and_inline_metadata_edit_work() {
        let mut s = State::default();
        s.toggle_upload_preset(1); // Steuer
        assert_eq!(s.active_preset, Some(1));
        assert_eq!(s.doc_tags.text, "Steuer, Beleg");
        assert!(!s.doc_prompt.text.is_empty());

        let mut rt = Runtime::new(s, view::view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);

        let shared = SharedContent::new()
            .with_subject("Telekom Rechnung")
            .with_file(
                FileHandle::from_bytes("telekom.pdf", b"%PDF-1.4".to_vec())
                    .with_mime("application/pdf"),
            );
        rt.update(|s, tx| s.handle_shared_content(&shared, tx));
        assert_eq!(rt.state.tab, ActiveTab::Send);
        assert_eq!(rt.state.doc_title.text, "Telekom Rechnung");
        assert_eq!(rt.state.pending_count(), 1);

        // Multi-page ephemeral camera capture ingests into RAM without altering doc_title.
        let camera_batch = SharedContent::new()
            .with_subject(crate::state::CAMERA_EPHEMERAL_SUBJECT)
            .with_file(
                FileHandle::from_bytes("Kamera_20261223_Seite_1.jpg", vec![0xFF, 0xD8, 0xFF, 0xD9])
                    .with_mime("image/jpeg"),
            )
            .with_file(
                FileHandle::from_bytes("Kamera_20261223_Seite_2.jpg", vec![0xFF, 0xD8, 0xFF, 0xD9])
                    .with_mime("image/jpeg"),
            );
        rt.update(|s, tx| s.handle_shared_content(&camera_batch, tx));
        assert_eq!(rt.state.doc_title.text, "Telekom Rechnung");
        assert_eq!(rt.state.pending_count(), 3);

        populate_demo_documents(&mut rt.state, true);
        rt.state.begin_edit_document();
        assert!(rt.state.editing_doc);
        assert_eq!(rt.state.edit_correspondent.text, "Stadtwerke Münster");
        rt.state.edit_title = rune::TextEdit::new("Stromrechnung 2026 (Geprüft)");
        rt.state.save_edit_document();
        assert!(!rt.state.editing_doc);
        assert_eq!(rt.state.documents[0].title, "Stromrechnung 2026 (Geprüft)");
    }

    #[test]
    fn desktop_and_mobile_chat_tab_sends_prompts_and_opens_source_documents() {
        let mut initial = State::default();
        populate_demo_chat(&mut initial);
        let mut rt = Runtime::new(initial, view::view, (980.0, 680.0), Env::new(true, 2.0));
        rt.frame(0.0);

        assert!(rt.find("chat-header").is_some());
        assert!(rt.find("chat-composer").is_some());
        assert!(rt.find("chat-source-2-128").is_some());

        // Clicking a RAG citation opens the referenced document directly.
        let (sx, sy) = rt.find("chat-source-2-128").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, ActiveTab::Documents);
        assert_eq!(rt.state.selected_doc_id, Some(128));

        // Clicking "KI-Chat zum Dokument" switches to document-scoped chat.
        let (cx, cy) = rt.find("doc-chat-btn").unwrap();
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, ActiveTab::Chat);
        assert!(matches!(rt.state.chat_scope, ChatScope::Document { id: 128, .. }));
        assert!(rt.find("chat-starter-0").is_some());

        // Clicking a starter prompt sends a message immediately.
        let (px, py) = rt.find("chat-starter-0").unwrap();
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.chat_messages.len(), 2);
    }

    #[test]
    fn clicking_document_preview_opens_zoomable_lightbox_and_closes_on_escape() {
        let mut initial = State::default();
        populate_demo_documents(&mut initial, true);
        let mut rt = Runtime::new(initial, view::view, (980.0, 680.0), Env::new(true, 2.0));
        rt.frame(0.0);

        assert!(rt.find("image-lightbox").is_none());
        let (x, y) = rt.find("doc-preview-img").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);

        assert!(rt.state.lightbox.is_some());
        assert!(rt.find("image-lightbox").is_some());

        let (zx, zy) = rt.find("lightbox-zoom-in").unwrap();
        rt.pointer_down(zx, zy);
        rt.pointer_up(zx, zy);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.lightbox.as_ref().unwrap().zoom > 1.35);

        let (cx, cy) = rt.find("lightbox-close-btn").unwrap();
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.lightbox.is_none());
    }

    #[test]
    fn mobile_lightbox_supports_touch_pinch_pan_and_double_tap() {
        use rune::{TouchPhase, WheelEvent};

        let mut initial = State::default();
        populate_demo_documents(&mut initial, true);
        initial.open_document_lightbox(128);
        let mut rt = Runtime::new(initial, view::view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);

        let (cx, cy) = rt.find("lightbox-stage").unwrap();
        assert_eq!(rt.state.lightbox.as_ref().unwrap().zoom, 1.0);

        // 1. Two-finger pinch spread zooms in smoothly around midpoint.
        rt.touch(1, TouchPhase::Started, cx - 35.0, cy, 0.10);
        rt.touch(2, TouchPhase::Started, cx + 35.0, cy, 0.10);
        rt.frame(1.0 / 60.0);
        rt.touch(1, TouchPhase::Moved, cx - 95.0, cy, 0.14);
        rt.touch(2, TouchPhase::Moved, cx + 95.0, cy, 0.14);
        rt.frame(1.0 / 60.0);
        rt.touch(1, TouchPhase::Ended, cx - 95.0, cy, 0.18);
        rt.touch(2, TouchPhase::Ended, cx + 95.0, cy, 0.18);
        rt.frame(1.0 / 60.0);

        let zoomed = rt.state.lightbox.as_ref().unwrap().zoom;
        assert!(zoomed > 1.8, "pinch spread must zoom in smoothly, got {zoomed}");

        // 2. Single tap while zoomed does NOT accidentally reset zoom.
        rt.touch(3, TouchPhase::Started, cx, cy, 0.40);
        rt.frame(1.0 / 60.0);
        rt.touch(3, TouchPhase::Ended, cx, cy, 0.44);
        rt.frame(1.0 / 60.0);
        assert!(
            (rt.state.lightbox.as_ref().unwrap().zoom - zoomed).abs() < 0.01,
            "single tap must not reset zoom"
        );

        // 3. One-finger 2D drag pans in BOTH X and Y.
        let pan_before = rt.state.lightbox.as_ref().unwrap().pan;
        rt.touch(4, TouchPhase::Started, cx, cy, 0.90);
        rt.frame(1.0 / 60.0);
        rt.touch(4, TouchPhase::Moved, cx + 50.0, cy - 40.0, 0.94);
        rt.frame(1.0 / 60.0);
        rt.touch(4, TouchPhase::Ended, cx + 50.0, cy - 40.0, 0.98);
        rt.frame(1.0 / 60.0);

        let pan_after = rt.state.lightbox.as_ref().unwrap().pan;
        assert!(
            pan_after[0] > pan_before[0] + 10.0,
            "horizontal 1-finger pan must work: {pan_before:?} -> {pan_after:?}"
        );
        assert!(
            pan_after[1] < pan_before[1] - 10.0,
            "vertical 1-finger pan must work: {pan_before:?} -> {pan_after:?}"
        );

        // 4. Double-tap resets zoom to 100%, and another double-tap zooms to 250%.
        rt.touch(5, TouchPhase::Started, cx, cy, 1.50);
        rt.frame(0.02);
        rt.touch(5, TouchPhase::Ended, cx, cy, 1.52);
        rt.frame(0.02);
        rt.touch(6, TouchPhase::Started, cx + 10.0, cy + 8.0, 1.60);
        rt.frame(0.02);
        rt.touch(6, TouchPhase::Ended, cx + 10.0, cy + 8.0, 1.62);
        rt.frame(0.02);

        let after_reset = rt.state.lightbox.as_ref().unwrap();
        assert_eq!(after_reset.zoom, 1.0);
        assert_eq!(after_reset.pan, [0.0, 0.0]);

        rt.frame(0.5);
        rt.touch(7, TouchPhase::Started, cx - 20.0, cy - 20.0, 2.20);
        rt.frame(0.02);
        rt.touch(7, TouchPhase::Ended, cx - 20.0, cy - 20.0, 2.22);
        rt.frame(0.02);
        rt.touch(8, TouchPhase::Started, cx - 15.0, cy - 18.0, 2.30);
        rt.frame(0.02);
        rt.touch(8, TouchPhase::Ended, cx - 15.0, cy - 18.0, 2.32);
        rt.frame(0.02);

        assert!(
            (rt.state.lightbox.as_ref().unwrap().zoom - crate::state::LIGHTBOX_DOUBLE_TAP_ZOOM).abs()
                < 0.05,
            "second double-tap should zoom to 2.5x, got {}",
            rt.state.lightbox.as_ref().unwrap().zoom
        );

        // 5. Desktop wheel zooms smoothly too.
        let z_before_wheel = rt.state.lightbox.as_ref().unwrap().zoom;
        rt.wheel_event(WheelEvent::new(0.0, 25.0).at(cx, cy));
        rt.frame(1.0 / 60.0);
        assert!(rt.state.lightbox.as_ref().unwrap().zoom > z_before_wheel);
    }
}
