//! Shared entry point for Windows/Linux Desktop (`src/main.rs`) and Android (`rune::android_main!`).

use std::sync::{Arc, Mutex};

use rune::prefs::Prefs;
use rune::{App, AppSpec, ColorScheme, FileHandle, Key, KeyEvent, Tx};
#[cfg(not(target_os = "android"))]
use rune::{MenuItem, Shortcut, Titlebar, WindowPlacement};
use rune_notify::Identity;

use crate::state::{
    APP_ID, APP_NAME, ActiveTab, ConnectionBanner, QueueStatus, State, load_placement,
};
use crate::view;

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Command('o') => view::pick_documents(tx),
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
        let identity = Identity::new(APP_ID, APP_NAME).icon_name("document-send");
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
        on_key: Some(on_key),
        scenes: &[
            ("default", |_| {}),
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
    let mut app = App::new(spec).color_scheme(initial_scheme);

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
    }

    #[test]
    fn android_manifest_has_internet_and_rune_activity() {
        let manifest = include_str!("../AndroidManifest.xml");
        assert!(manifest.contains("android.permission.INTERNET"));
        assert!(manifest.contains("android.permission.ACCESS_NETWORK_STATE"));
        assert!(manifest.contains(r#"android:value="paperless_ai""#));
        assert!(manifest.contains(r#"android:usesCleartextTraffic="true""#));
    }
}
