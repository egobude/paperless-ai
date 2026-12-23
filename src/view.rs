//! Responsive UI for Paperless-AI Desktop (Windows / Linux) and Android Mobile.
//! - Desktop (`window_size.0 >= 760`): Sidebar + 2-column workspace with native Drag & Drop,
//!   always-visible AI metadata panel, and custom frameless titlebar.
//! - Mobile (`window_size.0 < 760` or Android): Edge-to-edge 1-column tab layout with
//!   safe-area and soft-keyboard insets.

use rune::tok::{self, TextStyle, motion, type_};
use rune::{
    Color, ColorScheme, Cx, El, FileDialogOptions, PhotoFilter, PhotoPickerOptions, ScrollSpec,
    SurfaceFit, Tx, col, el, row, text,
};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Field, Kit, PaletteSeed,
    SegmentedControl, Switch, TextInput,
};

use crate::api::DocumentItem;
use crate::state::{
    ACCENT_LABELS, ActiveTab, ConnectionBanner, DOC_SORT_LABELS, QueueStatus, QueuedDocument,
    State, appearance_from_index, appearance_to_index, format_bytes,
};

const DESKTOP_BREAKPOINT: f32 = 760.0;

fn resolved_dark(scheme: ColorScheme, cx: &Cx<State>) -> bool {
    match scheme {
        ColorScheme::System => cx.system_dark(),
        ColorScheme::Light => false,
        ColorScheme::Dark => true,
    }
}

pub fn pick_documents(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Dokumente für Paperless-AI auswählen".into(),
        ..FileDialogOptions::default()
    }
    .filter(
        "Dokumente & Scans",
        &[
            "pdf", "png", "jpg", "jpeg", "webp", "tif", "tiff", "heic", "txt", "md", "docx",
            "xlsx", "odt",
        ],
    );

    tx.pick_files(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(handles)) if !handles.is_empty() => s.enqueue_handles(handles),
        Ok(_) => s.status_message = "Dokumentauswahl abgebrochen.".to_string(),
        Err(err) => s.status_message = format!("Dokument-Picker nicht verfügbar: {err}"),
    });
}

fn pick_photos(tx: &mut Tx) {
    let options = PhotoPickerOptions::new()
        .filter(PhotoFilter::Images)
        .unlimited();

    tx.pick_photos(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(handles)) if !handles.is_empty() => s.enqueue_handles(handles),
        Ok(_) => s.status_message = "Fotoauswahl abgebrochen.".to_string(),
        Err(err) => s.status_message = format!("Foto-Picker nicht verfügbar: {err}"),
    });
}

#[cfg(not(target_os = "android"))]
fn desktop_titlebar(t: tok::Theme, accent: Color, k: &Kit, maximized: bool, full_screen: bool) -> El {
    let mut left = row()
        .key("titlebar-left")
        .center_y()
        .gap(8.0)
        .child(el().size(10.0, 10.0).radius(3.0).fill(accent))
        .child(text("Paperless-AI Desktop").font(type_::TITLE).color(t.text));

    if full_screen {
        left = left.child(
            Badge::new("Vollbild")
                .variant(BadgeVariant::Accent)
                .build(k)
                .key("window-state"),
        );
    } else if maximized {
        left = left.child(
            Badge::new("Maximiert")
                .variant(BadgeVariant::Accent)
                .build(k)
                .key("window-state"),
        );
    }

    let min_icon = el().size(10.0, 1.5).radius(1.0).fill(t.text);
    let max_icon = if maximized {
        el()
            .size(10.0, 10.0)
            .child(
                el()
                    .size(7.0, 7.0)
                    .radius(1.5)
                    .border(1.4, t.text)
                    .absolute(3.0, 0.0),
            )
            .child(
                el()
                    .size(7.0, 7.0)
                    .radius(1.5)
                    .fill(t.bg)
                    .border(1.4, t.text)
                    .absolute(0.0, 3.0),
            )
    } else {
        el().size(9.5, 9.5).radius(1.5).border(1.5, t.text)
    };
    let close_icon = text("×")
        .font(TextStyle::new(16.0, 400.0))
        .color(t.text)
        .a11y_hidden();

    row()
        .key("titlebar")
        .w_full()
        .h(40.0)
        .pl(14.0)
        .pr(8.0)
        .center_y()
        .justify_between()
        .window_drag()
        .child(left)
        .child(
            row()
                .key("titlebar-controls")
                .center_y()
                .gap(4.0)
                .child(caption_btn(
                    t,
                    "window-minimize",
                    "Minimieren",
                    false,
                    t.hover,
                    min_icon,
                    |_, tx| tx.minimize(),
                ))
                .child(caption_btn(
                    t,
                    "window-maximize",
                    if maximized {
                        "Wiederherstellen"
                    } else {
                        "Maximieren"
                    },
                    maximized,
                    t.hover,
                    max_icon,
                    |_, tx| tx.toggle_maximized(),
                ))
                .child(caption_btn(
                    t,
                    "window-close",
                    "Schließen",
                    false,
                    Color::srgba_u8(230, 64, 64, 215),
                    close_icon,
                    |s, tx| {
                        s.save_settings();
                        tx.close_window();
                    },
                )),
        )
}

#[cfg(not(target_os = "android"))]
fn caption_btn(
    t: tok::Theme,
    key: &'static str,
    label: &'static str,
    checked: bool,
    hover_fill: Color,
    icon: El,
    action: fn(&mut State, &mut Tx),
) -> El {
    el()
        .key(key)
        .role("button")
        .label(label)
        .checked(checked)
        .focusable(true)
        .size(30.0, 26.0)
        .center()
        .radius(6.0)
        .hover(hover_fill)
        .press(t.press)
        .on_press(action)
        .child(icon)
}

fn section_card(t: tok::Theme, key: &'static str, title: &'static str) -> El {
    col()
        .key(key)
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text(title).font(type_::SECTION).color(t.text_secondary))
}

fn connection_pill(s: &State, k: &Kit) -> El {
    let (label, variant) = match &s.connection {
        ConnectionBanner::Connected {
            version,
            authenticated: true,
            ..
        } => (format!("Verbunden · v{version}"), BadgeVariant::Success),
        ConnectionBanner::Connected {
            authenticated: false,
            ..
        } => ("API-Key prüfen".to_string(), BadgeVariant::Warning),
        ConnectionBanner::Testing => ("Prüfe…".to_string(), BadgeVariant::Accent),
        ConnectionBanner::Error(_) => ("Verbindungsfehler".to_string(), BadgeVariant::Danger),
        ConnectionBanner::Unconfigured => {
            if s.is_configured() {
                ("Bereit".to_string(), BadgeVariant::Neutral)
            } else {
                ("Server einrichten".to_string(), BadgeVariant::Warning)
            }
        }
    };

    el()
        .key("conn-pill")
        .role("button")
        .label("Server-Verbindung öffnen")
        .focusable(true)
        .on_press(|s: &mut State| s.tab = ActiveTab::Settings)
        .child(Badge::new(label).variant(variant).build(k))
}

fn queue_item_row(doc: &QueuedDocument, t: tok::Theme, k: &Kit, uploading: bool) -> El {
    let doc_id = doc.id;
    let (badge_label, badge_variant) = match &doc.status {
        QueueStatus::Ready => ("Bereit".to_string(), BadgeVariant::Neutral),
        QueueStatus::Uploading => ("Lädt hoch…".to_string(), BadgeVariant::Accent),
        QueueStatus::Stored { doc_id: Some(n) } => {
            (format!("Gespeichert #{n}"), BadgeVariant::Success)
        }
        QueueStatus::Stored { doc_id: None } => ("Gespeichert".to_string(), BadgeVariant::Success),
        QueueStatus::Queued => ("In KI-Queue".to_string(), BadgeVariant::Accent),
        QueueStatus::Duplicate { .. } => ("Duplikat".to_string(), BadgeVariant::Warning),
        QueueStatus::Failed(_) => ("Fehler".to_string(), BadgeVariant::Danger),
    };

    let meta = format!("{} · {}", format_bytes(doc.size_bytes), doc.mime);
    let mut info_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(doc.name.clone()).font(type_::LABEL).color(t.text).wrap())
        .child(text(meta).font(type_::BODY).color(t.text_secondary));

    if let QueueStatus::Failed(err) = &doc.status {
        info_col = info_col.child(
            text(err.clone())
                .font(type_::BODY)
                .color(Color::srgb_u8(235, 90, 90))
                .wrap(),
        );
    }

    let mut r = row()
        .key(format!("queue-item-{doc_id}"))
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .radius(10.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .child(info_col)
        .child(Badge::new(badge_label).variant(badge_variant).build(k));

    if !uploading {
        let remove = el()
            .key(format!("remove-{doc_id}"))
            .role("button")
            .label(format!("{} entfernen", doc.name))
            .focusable(true)
            .size(28.0, 28.0)
            .center()
            .radius(8.0)
            .hover(t.hover)
            .press(t.press)
            .on_press(move |s: &mut State| s.remove_queued(doc_id))
            .child(
                text("×")
                    .font(TextStyle::new(15.0, 500.0))
                    .color(t.text_secondary)
                    .a11y_hidden(),
            );
        r = r.child(remove);
    }

    r
}

fn intake_buttons(t: tok::Theme, accent: Color) -> El {
    let pick_docs_btn = el()
        .key("pick-docs-btn")
        .role("button")
        .label("Dokumente wählen")
        .focusable(true)
        .grow(1.0)
        .min_h(52.0)
        .px(14.0)
        .py(10.0)
        .center()
        .radius(12.0)
        .fill(accent)
        .hover(accent.alpha(0.9))
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(|_: &mut State, tx: &mut Tx| pick_documents(tx))
        .child(
            col()
                .center()
                .gap(2.0)
                .child(text("Dokumente wählen").font(type_::TITLE).color(t.knob))
                .child(
                    text("PDF, Scans, Office")
                        .font(type_::BODY)
                        .color(t.knob.alpha(0.85)),
                ),
        );

    let pick_photos_btn = el()
        .key("pick-photos-btn")
        .role("button")
        .label("Fotos wählen")
        .focusable(true)
        .grow(1.0)
        .min_h(52.0)
        .px(14.0)
        .py(10.0)
        .center()
        .radius(12.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .hover(t.hover)
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(|_: &mut State, tx: &mut Tx| pick_photos(tx))
        .child(
            col()
                .center()
                .gap(2.0)
                .child(text("Fotos / Galerie").font(type_::TITLE).color(t.text))
                .child(
                    text("Belege & Seiten")
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        );

    row()
        .w_full()
        .gap(10.0)
        .child(pick_docs_btn)
        .child(pick_photos_btn)
}

fn drop_zone(s: &State, t: tok::Theme, accent: Color) -> El {
    let active = s.drag_over;
    let fill = if active { accent.alpha(0.14) } else { t.bg };
    let border = if active { accent } else { t.card_border };

    col()
        .key("drop-zone")
        .w_full()
        .min_h(88.0)
        .px(16.0)
        .py(14.0)
        .center()
        .gap(4.0)
        .radius(12.0)
        .fill(fill)
        .border(if active { 2.0 } else { 1.0 }, border)
        .on_drop_files(|s: &mut State, paths, _| {
            s.drag_over = false;
            s.enqueue_paths(paths);
        })
        .on_drop_hover(|s: &mut State, over, _| {
            s.drag_over = over;
        })
        .child(
            text(if active {
                "Dateien jetzt loslassen zum Hinzufügen"
            } else {
                "Dateien hierher ziehen (Drag & Drop)"
            })
            .font(type_::TITLE)
            .color(if active { accent } else { t.text }),
        )
        .child(
            text("PDF, Bilder, Scans oder Office-Dokumente direkt aus dem Explorer ablegen")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        )
}

fn queue_card(s: &State, t: tok::Theme, k: &Kit, is_desktop: bool) -> El {
    let mut card = section_card(t, "queue-card", "WARTESCHLANGE");
    if s.queue.is_empty() {
        let hint = if is_desktop {
            "Noch keine Dateien in der Warteschlange. Ziehe Dateien in das Feld oben oder nutze „Dokumente wählen“ (Ctrl+O)."
        } else {
            "Noch keine Dateien ausgewählt. Tippe oben auf „Dokumente wählen“ oder „Fotos / Galerie“."
        };
        card = card.child(text(hint).font(type_::BODY).color(t.text_secondary).wrap());
    } else {
        let mut list = col().w_full().gap(8.0);
        for doc in &s.queue {
            list = list.child(queue_item_row(doc, t, k, s.uploading));
        }
        card = card.child(list);
    }
    card
}

fn send_action_row(s: &State, k: &Kit) -> El {
    let pending = s.pending_count();
    let send_label = if s.uploading {
        "Wird hochgeladen…".to_string()
    } else if pending == 0 {
        "An Paperless-AI senden".to_string()
    } else if pending == 1 {
        "1 Dokument senden".to_string()
    } else {
        format!("{pending} Dokumente senden")
    };

    let mut send_btn = Button::new(send_label)
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Large)
        .on_press(|s: &mut State| s.start_upload());
    if pending == 0 || s.uploading {
        send_btn = send_btn.disabled(true);
    }

    let mut action_row = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(send_btn.build(k).key("send-btn").grow(1.0));

    if s.finished_count() > 0 && !s.uploading {
        action_row = action_row.child(
            Button::new("Leeren")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Large)
                .on_press(|s: &mut State| s.clear_finished())
                .build(k)
                .key("clear-done-btn"),
        );
    }
    action_row
}

fn metadata_card(s: &State, t: tok::Theme, accent: Color, k: &Kit, always_expanded: bool) -> El {
    let mut header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text("KI-VERARBEITUNG & METADATEN")
                .font(type_::SECTION)
                .color(t.text_secondary),
        );

    if !always_expanded {
        header = header.child(
            Button::new(if s.show_metadata { "Weniger" } else { "Optionen" })
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut State| s.show_metadata = !s.show_metadata)
                .build(k)
                .key("toggle-meta-btn"),
        );
    }

    let mut card = col()
        .key("meta-card")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(header)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text("Sofort mit KI analysieren").font(type_::LABEL).color(t.text))
                        .child(
                            text("Titel, Tags & Korrespondent automatisch durch Paperless-AI erkennen.")
                                .font(type_::BODY)
                                .color(t.text_secondary)
                                .wrap(),
                        ),
                )
                .child(
                    Switch::new(s.run_ai_analysis)
                        .key("ai-switch")
                        .label("KI-Analyse starten")
                        .hide_label()
                        .track_on_color(accent)
                        .on_toggle(|s: &mut State| {
                            s.run_ai_analysis = !s.run_ai_analysis;
                            s.save_settings();
                        })
                        .build(k),
                ),
        );

    if always_expanded || s.show_metadata {
        card = card
            .child(el().w_full().h(1.0).fill(t.separator))
            .child(
                Field::new()
                    .label("Titel (optional)")
                    .control(
                        TextInput::new(&s.doc_title)
                            .label("Dokumenttitel")
                            .placeholder("Leer lassen für KI-Titel")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.doc_title)
                            .build(k)
                            .key("doc-title-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Tags (kommagetrennt)")
                    .control(
                        TextInput::new(&s.doc_tags)
                            .label("Tags")
                            .placeholder("z. B. Rechnung, Steuer")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.doc_tags)
                            .build(k)
                            .key("doc-tags-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Korrespondent (optional)")
                    .control(
                        TextInput::new(&s.doc_correspondent)
                            .label("Korrespondent")
                            .placeholder("z. B. Finanzamt")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.doc_correspondent)
                            .build(k)
                            .key("doc-corr-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Zusätzlicher KI-Hinweis (Prompt)")
                    .control(
                        TextInput::new(&s.doc_prompt)
                            .label("KI-Hinweis")
                            .placeholder("z. B. Als Beleg für 2026 kategorisieren")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.doc_prompt)
                            .build(k)
                            .key("doc-prompt-input"),
                    )
                    .build(k),
            );
    }

    card
}

fn status_card(s: &State, t: tok::Theme) -> El {
    let mut card = section_card(t, "status-card", "STATUS & VERLAUF").child(
        text(s.status_message.clone())
            .font(type_::BODY)
            .color(t.text)
            .wrap(),
    );

    if !s.recent_uploads.is_empty() {
        let mut hist = col().w_full().gap(4.0).pt(4.0);
        for (idx, line) in s.recent_uploads.iter().take(5).enumerate() {
            hist = hist.child(
                text(format!("• {line}"))
                    .key(format!("recent-{idx}"))
                    .font(type_::BODY)
                    .color(t.text_secondary)
                    .wrap(),
            );
        }
        card = card
            .child(el().w_full().h(1.0).fill(t.separator))
            .child(hist);
    }
    card
}

fn settings_content(s: &State, t: tok::Theme, dark: bool, accent: Color, k: &Kit) -> El {
    let server_card = section_card(t, "server-card", "PAPERLESS-AI SERVER (STANDALONE)")
        .child(
            Field::new()
                .label("Server-URL")
                .suffix("Beispiel: http://192.168.178.67:30226 oder https://paperless.deine-domain.de")
                .control(
                    TextInput::new(&s.server_url)
                        .label("Server-URL")
                        .placeholder("http://192.168.178.67:30226")
                        .width(None)
                        .on_edit(|s: &mut State| &mut s.server_url)
                        .on_submit(|s: &mut State, _: &mut Tx| s.test_server_connection())
                        .build(k)
                        .key("server-url-input"),
                )
                .build(k),
        )
        .child(
            Field::new()
                .label("API-Key (x-api-key)")
                .suffix("In Paperless-AI unter Einstellungen → API-Keys erzeugen. Wird im System-Keystore gespeichert.")
                .control(
                    TextInput::new(&s.api_key)
                        .label("Paperless-AI API-Key")
                        .placeholder("API-Key einfügen")
                        .secure()
                        .width(None)
                        .on_edit(|s: &mut State| &mut s.api_key)
                        .on_submit(|s: &mut State, _: &mut Tx| s.test_server_connection())
                        .build(k)
                        .key("api-key-input"),
                )
                .build(k),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    Button::new("Verbindung testen")
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::Regular)
                        .on_press(|s: &mut State| s.test_server_connection())
                        .build(k)
                        .key("test-conn-btn"),
                )
                .child(
                    Button::new("Speichern")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Regular)
                        .on_press(|s: &mut State| {
                            s.save_settings();
                            s.status_message = "Einstellungen gespeichert.".to_string();
                        })
                        .build(k)
                        .key("save-settings-btn"),
                ),
        )
        .child(
            text(s.status_message.clone())
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );

    let defaults_card = section_card(t, "defaults-card", "UPLOAD-STANDARDS")
        .child(
            Field::new()
                .label("Standard-Bibliothek (optional)")
                .control(
                    TextInput::new(&s.default_library)
                        .label("Standard-Bibliothek")
                        .placeholder("Leer = Standard-Bibliothek des Nutzers")
                        .width(None)
                        .on_edit(|s: &mut State| &mut s.default_library)
                        .build(k)
                        .key("default-lib-input"),
                )
                .build(k),
        )
        .child(
            Field::new()
                .label("Standard-Tags (kommagetrennt, optional)")
                .control(
                    TextInput::new(&s.default_tags)
                        .label("Standard-Tags")
                        .placeholder("z. B. Eingang, Beleg")
                        .width(None)
                        .on_edit(|s: &mut State| &mut s.default_tags)
                        .build(k)
                        .key("default-tags-input"),
                )
                .build(k),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text("Hintergrund-Queue (background=true)")
                                .font(type_::LABEL)
                                .color(t.text),
                        )
                        .child(
                            text("Schnelle Antwort bei vielen Seiten; Verarbeitung läuft asynchron im Archiv.")
                                .font(type_::BODY)
                                .color(t.text_secondary)
                                .wrap(),
                        ),
                )
                .child(
                    Switch::new(s.background_upload)
                        .key("bg-upload-switch")
                        .label("Hintergrund-Queue aktivieren")
                        .hide_label()
                        .track_on_color(accent)
                        .on_toggle(|s: &mut State| {
                            s.background_upload = !s.background_upload;
                            s.save_settings();
                        })
                        .build(k),
                ),
        );

    let mut swatches = row().key("accent-swatches").center_y().gap(8.0);
    for (idx, name) in ACCENT_LABELS.iter().enumerate() {
        let swatch_color = tok::accent(idx, dark);
        let active = s.accent_idx == idx;
        swatches = swatches.child(
            el()
                .key(format!("accent-{idx}"))
                .role("radio")
                .label(format!("Akzentfarbe {name}"))
                .checked(active)
                .focusable(true)
                .size(24.0, 24.0)
                .center()
                .radius(12.0)
                .border(
                    if active { 2.0 } else { 1.0 },
                    if active { t.text } else { t.card_border },
                )
                .motion(motion::SNAPPY)
                .on_press(move |s: &mut State| s.set_accent(idx))
                .child(el().size(14.0, 14.0).radius(7.0).fill(swatch_color)),
        );
    }

    let appearance_card = section_card(t, "appearance-card", "DESIGN")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(text("Erscheinungsbild").font(type_::LABEL).color(t.text))
                .child(
                    SegmentedControl::new(
                        &["System", "Hell", "Dunkel"],
                        Some(appearance_to_index(s.appearance)),
                    )
                    .key("theme-segmented")
                    .label("Erscheinungsbild")
                    .fit()
                    .on_pick(|s: &mut State, idx: usize, tx: &mut Tx| {
                        s.set_appearance(appearance_from_index(idx), tx);
                    })
                    .build(k),
                ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(text("Akzentfarbe").font(type_::LABEL).color(t.text))
                .child(swatches),
        );

    col()
        .key("settings-tab")
        .w_full()
        .gap(12.0)
        .child(server_card)
        .child(defaults_card)
        .child(appearance_card)
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let raw = hex.trim().strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some(Color::srgba_u8(r, g, b, 255))
}

fn file_kind_label(doc: &DocumentItem) -> &'static str {
    let mime = doc.mime_type.as_deref().unwrap_or("");
    if mime.contains("pdf") {
        "PDF"
    } else if mime.starts_with("image/") {
        "IMG"
    } else if mime.contains("word") || mime.contains("officedocument") || mime.contains("text") {
        "DOC"
    } else {
        "FILE"
    }
}

fn short_date(raw: Option<&str>) -> Option<&str> {
    let s = raw?.trim();
    if s.len() >= 10 {
        Some(&s[..10])
    } else if !s.is_empty() {
        Some(s)
    } else {
        None
    }
}

fn doc_status_badge(status: Option<&str>, k: &Kit) -> Option<El> {
    let (label, variant) = match status? {
        "processed" => ("KI fertig", BadgeVariant::Success),
        "failed" => ("Fehler", BadgeVariant::Danger),
        "skipped" => ("Übersprungen", BadgeVariant::Neutral),
        _ => return None,
    };
    Some(Badge::new(label).variant(variant).build(k))
}

fn tag_pills_row(s: &State, tag_ids: &[u64], t: tok::Theme, max_tags: usize) -> Option<El> {
    if tag_ids.is_empty() {
        return None;
    }
    let mut pills = row().w_full().center_y().gap(6.0);
    for &tid in tag_ids.iter().take(max_tags) {
        let name = s.metadata.tag_name(tid);
        let dot_color = s
            .metadata
            .tags
            .get(&tid)
            .and_then(|item| item.color.as_deref())
            .and_then(parse_hex_color);
        let mut pill = row()
            .center_y()
            .gap(4.0)
            .px(7.0)
            .py(2.0)
            .radius(999.0)
            .fill(t.bg)
            .border(1.0, t.card_border);
        if let Some(c) = dot_color {
            pill = pill.child(el().size(6.0, 6.0).radius(3.0).fill(c));
        }
        pill = pill.child(
            text(name)
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_secondary),
        );
        pills = pills.child(pill);
    }
    if tag_ids.len() > max_tags {
        pills = pills.child(
            text(format!("+{}", tag_ids.len() - max_tags))
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_secondary),
        );
    }
    Some(pills)
}

fn docs_toolbar(s: &State, t: tok::Theme, k: &Kit, compact: bool) -> El {
    let mut search_row = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            TextInput::new(&s.doc_search)
                .label("Dokumente durchsuchen")
                .placeholder("Suchen (Titel, Volltext, tag:Steuer…)")
                .width(None)
                .on_edit(|s: &mut State| &mut s.doc_search)
                .on_submit(|s: &mut State, _: &mut Tx| s.load_documents(false))
                .build(k)
                .key("doc-search-input")
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            Button::new("Suchen")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut State| s.load_documents(false))
                .build(k)
                .key("doc-search-btn"),
        );

    if !s.doc_search.text.is_empty() {
        search_row = search_row.child(
            Button::new("×")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut State| s.clear_doc_search())
                .build(k)
                .key("doc-search-clear-btn"),
        );
    }

    let count_text = if s.docs_loading {
        "Lade Dokumente…".to_string()
    } else if let Some(total) = s.docs_total {
        if total == 1 {
            "1 Dokument im Archiv".to_string()
        } else {
            format!("{total} Dokumente im Archiv")
        }
    } else if !s.documents.is_empty() {
        format!("{} geladen", s.documents.len())
    } else if s.is_configured() {
        "Bereit zum Laden".to_string()
    } else {
        "Server nicht konfiguriert".to_string()
    };

    let sort_control = SegmentedControl::new(&DOC_SORT_LABELS, Some(s.doc_sort_idx))
        .key("doc-sort-segmented")
        .label("Sortierung")
        .fit()
        .on_pick(|s: &mut State, idx: usize, _: &mut Tx| s.set_doc_sort(idx))
        .build(k);

    let refresh_btn = Button::new(if s.docs_loading { "Lädt…" } else { "Aktualisieren" })
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .disabled(s.docs_loading)
        .on_press(|s: &mut State| s.load_documents(false))
        .build(k)
        .key("doc-refresh-btn");

    let controls_row = if compact {
        col()
            .w_full()
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .gap(8.0)
                    .child(text(count_text).font(type_::BODY).color(t.text_secondary))
                    .child(refresh_btn),
            )
            .child(sort_control)
    } else {
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(12.0)
            .child(text(count_text).font(type_::BODY).color(t.text_secondary))
            .child(
                row()
                    .center_y()
                    .gap(8.0)
                    .child(sort_control)
                    .child(refresh_btn),
            )
    };

    col()
        .key("docs-toolbar")
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(search_row)
        .child(controls_row)
}

fn doc_list_item(s: &State, doc: &DocumentItem, t: tok::Theme, accent: Color, k: &Kit) -> El {
    let doc_id = doc.id;
    let selected = s.selected_doc_id == Some(doc_id);

    let mut thumb = el()
        .size(44.0, 58.0)
        .radius(6.0)
        .clip_rounded(6.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .center();
    if let Some(img) = s.thumbnails.get(&doc_id) {
        thumb = thumb.pixels_fit(img.pixels(), SurfaceFit::Fit);
    } else {
        thumb = thumb.child(
            text(file_kind_label(doc))
                .font(TextStyle::new(10.0, 700.0))
                .color(t.text_secondary),
        );
    }

    let mut meta_parts: Vec<String> = Vec::new();
    if let Some(cid) = doc.correspondent {
        meta_parts.push(s.metadata.correspondent_name(cid));
    }
    if let Some(date) = short_date(doc.created.as_deref().or(doc.added.as_deref())) {
        meta_parts.push(date.to_string());
    }
    if let Some(pages) = doc.page_count {
        meta_parts.push(format!("{pages} S."));
    }
    let meta_line = if meta_parts.is_empty() {
        format!("Dokument #{doc_id}")
    } else {
        meta_parts.join(" · ")
    };

    let mut title_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(6.0)
        .child(
            text(doc.title.clone())
                .font(type_::LABEL)
                .color(t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        );
    if let Some(badge) = doc_status_badge(doc.status.as_deref(), k) {
        title_row = title_row.child(badge);
    }

    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(title_row)
        .child(
            text(meta_line)
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    if let Some(pills) = tag_pills_row(s, &doc.tags, t, 3) {
        info = info.child(pills);
    }

    row()
        .key(format!("doc-item-{doc_id}"))
        .role("button")
        .label(format!("Dokument {} öffnen", doc.title))
        .checked(selected)
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .radius(12.0)
        .fill(if selected {
            accent.alpha(0.14)
        } else {
            t.card
        })
        .border(
            if selected { 1.5 } else { 1.0 },
            if selected { accent } else { t.card_border },
        )
        .hover(t.hover)
        .press(t.press)
        .on_press(move |s: &mut State| s.select_document(doc_id))
        .child(thumb)
        .child(info)
}

fn doc_list_column(s: &State, t: tok::Theme, accent: Color, k: &Kit) -> El {
    let mut list = col().key("docs-list").w_full().gap(8.0);

    if let Some(err) = &s.docs_error {
        list = list.child(
            col()
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(8.0)
                .radius(12.0)
                .fill(t.card)
                .border(1.0, Color::srgba_u8(220, 72, 72, 160))
                .child(text(err.clone()).font(type_::BODY).color(t.text).wrap())
                .child(
                    Button::new("Einstellungen öffnen")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(|s: &mut State| s.tab = ActiveTab::Settings)
                        .build(k)
                        .key("docs-err-settings-btn"),
                ),
        );
    } else if !s.is_configured() {
        list = list.child(
            col()
                .w_full()
                .px(16.0)
                .py(18.0)
                .gap(10.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text("Paperless-AI Server noch nicht verbunden")
                        .font(type_::LABEL)
                        .color(t.text),
                )
                .child(
                    text("Hinterlege deine Server-URL und deinen API-Key in den Einstellungen, um deine Dokumente anzuzeigen.")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                )
                .child(
                    Button::new("Zu den Einstellungen")
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::Regular)
                        .on_press(|s: &mut State| s.tab = ActiveTab::Settings)
                        .build(k)
                        .key("docs-setup-btn"),
                ),
        );
    } else if s.docs_loading && s.documents.is_empty() {
        list = list.child(
            col()
                .w_full()
                .px(16.0)
                .py(22.0)
                .center()
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text("Lade Dokumente von Paperless-AI…")
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        );
    } else if s.documents.is_empty() {
        list = list.child(
            col()
                .w_full()
                .px(16.0)
                .py(20.0)
                .gap(8.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text("Keine Dokumente gefunden")
                        .font(type_::LABEL)
                        .color(t.text),
                )
                .child(
                    text("Passe den Suchbegriff an oder lade neue Dokumente im Tab „Senden“ hoch.")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );
    } else {
        for doc in &s.documents {
            list = list.child(doc_list_item(s, doc, t, accent, k));
        }
        if s.docs_next_cursor.is_some() {
            list = list.child(
                Button::new(if s.docs_loading_more {
                    "Lade weitere Dokumente…"
                } else {
                    "Weitere Dokumente laden"
                })
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .disabled(s.docs_loading_more)
                .on_press(|s: &mut State| s.load_documents(true))
                .build(k)
                .key("docs-load-more-btn")
                .w_full(),
            );
        }
    }

    list
}

fn meta_kv_row(label: &'static str, value: String, t: tok::Theme) -> El {
    row()
        .w_full()
        .gap(12.0)
        .child(
            text(label)
                .font(type_::BODY)
                .color(t.text_secondary)
                .w(104.0),
        )
        .child(
            text(value)
                .font(type_::LABEL)
                .color(t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
}

fn doc_detail_pane(s: &State, t: tok::Theme, k: &Kit, show_back: bool) -> El {
    let mut pane = col().key("doc-detail-pane").w_full().gap(12.0);

    if show_back {
        pane = pane.child(
            row().w_full().child(
                Button::new("← Zurück zur Übersicht")
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Regular)
                    .on_press(|s: &mut State| {
                        s.selected_doc_id = None;
                        s.file_action_status = None;
                    })
                    .build(k)
                    .key("doc-back-btn"),
            ),
        );
    }

    let Some(doc) = s.selected_document_item() else {
        return pane.child(
            col()
                .w_full()
                .px(20.0)
                .py(36.0)
                .center()
                .gap(8.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text("Dokument auswählen")
                        .font(type_::TITLE)
                        .color(t.text),
                )
                .child(
                    text("Klicke links auf ein Dokument, um Vorschau, Metadaten und erkannten Text anzuzeigen oder die Datei zu öffnen.")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );
    };

    let doc_id = doc.id;
    let detail = s
        .selected_detail
        .as_ref()
        .filter(|d| d.item.id == doc_id);

    // Visual preview box (rendered thumbnail from Paperless-AI)
    let mut preview_box = el()
        .key("doc-preview-img")
        .w_full()
        .h(230.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .center();
    if let Some(img) = s.thumbnails.get(&doc_id) {
        preview_box = preview_box.pixels_fit(img.pixels(), SurfaceFit::Fit);
    } else if s.thumb_failed.contains(&doc_id) {
        preview_box = preview_box.child(
            text("Keine Bildvorschau – mit „Öffnen“ direkt anzeigen")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    } else {
        preview_box = preview_box.child(
            text("Vorschau wird geladen…")
                .font(type_::BODY)
                .color(t.text_secondary),
        );
    }

    let mut header_badges = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(Badge::new(format!("#{doc_id}")).variant(BadgeVariant::Neutral).build(k))
        .child(Badge::new(file_kind_label(doc)).variant(BadgeVariant::Subtle).build(k));
    if let Some(badge) = doc_status_badge(doc.status.as_deref(), k) {
        header_badges = header_badges.child(badge);
    }

    let open_label = if s.file_action_busy {
        "Lade…"
    } else {
        "Öffnen"
    };
    let actions = row()
        .key("doc-actions-row")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            Button::new(open_label)
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .disabled(s.file_action_busy)
                .on_press(|s: &mut State| s.open_selected_document_file())
                .build(k)
                .key("doc-open-btn")
                .grow(1.0),
        )
        .child(
            Button::new("Speichern")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .disabled(s.file_action_busy)
                .on_press(|s: &mut State, tx: &mut Tx| s.save_selected_document_file(tx))
                .build(k)
                .key("doc-save-btn"),
        )
        .child(
            Button::new("Web-UI")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut State, tx: &mut Tx| s.open_selected_in_browser(tx))
                .build(k)
                .key("doc-web-btn"),
        );

    let mut top_card = col()
        .key("doc-preview-card")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(preview_box)
        .child(
            text(doc.title.clone())
                .font(TextStyle::new(17.0, 600.0))
                .color(t.text)
                .wrap(),
        )
        .child(header_badges)
        .child(actions);

    if let Some(msg) = &s.file_action_status {
        top_card = top_card.child(
            text(msg.clone())
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    }

    // Metadata card
    let mut meta_card = section_card(t, "doc-meta-card", "METADATEN");
    if let Some(cid) = doc.correspondent {
        meta_card = meta_card.child(meta_kv_row("Korrespondent", s.metadata.correspondent_name(cid), t));
    }
    if let Some(dtid) = doc.document_type {
        meta_card = meta_card.child(meta_kv_row("Dokumenttyp", s.metadata.document_type_name(dtid), t));
    }
    if let Some(created) = short_date(doc.created.as_deref()) {
        meta_card = meta_card.child(meta_kv_row("Erstellt", created.to_string(), t));
    }
    if let Some(added) = short_date(doc.added.as_deref()) {
        meta_card = meta_card.child(meta_kv_row("Hinzugefügt", added.to_string(), t));
    }
    if let Some(pages) = doc.page_count {
        meta_card = meta_card.child(meta_kv_row("Seiten", pages.to_string(), t));
    }
    if let Some(fname) = &doc.original_file_name {
        meta_card = meta_card.child(meta_kv_row("Datei", fname.clone(), t));
    }
    if let Some(pills) = tag_pills_row(s, &doc.tags, t, 12) {
        meta_card = meta_card
            .child(el().w_full().h(1.0).fill(t.separator))
            .child(pills);
    }

    // OCR / extracted text card
    let ocr_body = if s.detail_loading && detail.is_none() {
        "Lade Dokumentinhalt…".to_string()
    } else if let Some(err) = &s.detail_error {
        err.clone()
    } else if let Some(d) = detail {
        let trimmed = d.content.trim();
        if trimmed.is_empty() {
            "Kein extrahierter Text für dieses Dokument vorhanden.".to_string()
        } else if trimmed.chars().count() > 4000 {
            let cut: String = trimmed.chars().take(4000).collect();
            format!("{cut}…\n\n(Gekürzt – vollständiges Dokument über „Öffnen“ ansehen)")
        } else {
            trimmed.to_string()
        }
    } else {
        "Tippe auf ein Dokument, um den erkannten Text zu laden.".to_string()
    };

    let ocr_card = section_card(t, "doc-ocr-card", "ERKANNTER TEXT (OCR)").child(
        text(ocr_body)
            .font(type_::BODY)
            .color(t.text)
            .wrap(),
    );

    pane.child(top_card).child(meta_card).child(ocr_card)
}

fn desktop_sidebar(s: &State, t: tok::Theme, accent: Color, k: &Kit) -> El {
    let nav_item = |key: &'static str, label: &'static str, target: ActiveTab, badge: Option<usize>| {
        let active = s.tab == target;
        let mut r = row()
            .key(key)
            .role("tab")
            .label(label)
            .checked(active)
            .focusable(true)
            .w_full()
            .h(36.0)
            .px(12.0)
            .center_y()
            .justify_between()
            .radius(8.0)
            .fill(if active { accent.alpha(0.16) } else { Color::TRANSPARENT })
            .hover(t.hover)
            .press(t.press)
            .on_press(move |s: &mut State| {
                if target == ActiveTab::Documents {
                    s.open_documents_tab();
                } else {
                    s.tab = target;
                }
            })
            .child(
                text(label)
                    .font(type_::LABEL)
                    .color(if active { accent } else { t.text }),
            );
        if let Some(count) = badge.filter(|&c| c > 0) {
            r = r.child(
                Badge::new(count.to_string())
                    .variant(if active {
                        BadgeVariant::Accent
                    } else {
                        BadgeVariant::Neutral
                    })
                    .build(k),
            );
        }
        r
    };

    col()
        .key("desktop-sidebar")
        .w(230.0)
        .h_full()
        .px(14.0)
        .py(18.0)
        .gap(14.0)
        .fill(t.card)
        .child(
            col()
                .gap(4.0)
                .child(
                    text("Paperless-AI")
                        .font(TextStyle::new(20.0, 600.0))
                        .color(t.text),
                )
                .child(
                    text("Desktop App")
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        )
        .child(connection_pill(s, k))
        .child(el().w_full().h(1.0).fill(t.separator))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(nav_item(
                    "nav-send",
                    "Dokumente senden",
                    ActiveTab::Send,
                    Some(s.pending_count()),
                ))
                .child(nav_item(
                    "nav-documents",
                    "Dokumente",
                    ActiveTab::Documents,
                    s.docs_total.map(|c| c as usize),
                ))
                .child(nav_item(
                    "nav-settings",
                    "Einstellungen",
                    ActiveTab::Settings,
                    None,
                )),
        )
        .child(el().grow(1.0))
        .child(el().w_full().h(1.0).fill(t.separator))
        .child(
            col()
                .gap(4.0)
                .child(text("SHORTCUTS").font(type_::SECTION).color(t.text_secondary))
                .child(text("Ctrl+O  Dateien öffnen").font(type_::BODY).color(t.text_secondary))
                .child(text("Ctrl+D  Dokumente").font(type_::BODY).color(t.text_secondary))
                .child(text("Ctrl+R  Aktualisieren").font(type_::BODY).color(t.text_secondary))
                .child(text("Ctrl+,  Einstellungen").font(type_::BODY).color(t.text_secondary))
                .child(text("F11     Vollbild").font(type_::BODY).color(t.text_secondary)),
        )
}

fn desktop_layout(s: &State, t: tok::Theme, dark: bool, accent: Color, k: &Kit) -> El {
    let content_pane = match s.tab {
        ActiveTab::Documents => {
            let list_scroll = col()
                .key("desktop-docs-list")
                .w(340.0)
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .pr(4.0)
                .child(doc_list_column(s, t, accent, k));

            let detail_scroll = col()
                .key("desktop-docs-detail")
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .pr(4.0)
                .child(doc_detail_pane(s, t, k, false));

            col()
                .key("content")
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .h_full()
                .px(24.0)
                .py(18.0)
                .gap(14.0)
                .child(docs_toolbar(s, t, k, false))
                .child(
                    row()
                        .key("desktop-docs-split")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .gap(16.0)
                        .child(list_scroll)
                        .child(detail_scroll),
                )
        }
        ActiveTab::Send => {
            let left_col = col()
                .key("desktop-send-left")
                .grow(1.0)
                .min_w(0.0)
                .gap(14.0)
                .child(
                    section_card(t, "intake-card", "DOKUMENTE HINZUFÜGEN")
                        .child(drop_zone(s, t, accent))
                        .child(intake_buttons(t, accent)),
                )
                .child(queue_card(s, t, k, true))
                .child(send_action_row(s, k));

            let right_col = col()
                .key("desktop-send-right")
                .w(320.0)
                .gap(14.0)
                .child(metadata_card(s, t, accent, k, true))
                .child(status_card(s, t));

            col()
                .key("content")
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .h_full()
                .scroll(ScrollSpec::default())
                .px(24.0)
                .py(20.0)
                .child(
                    row()
                        .key("desktop-workspace")
                        .w_full()
                        .gap(16.0)
                        .child(left_col)
                        .child(right_col),
                )
        }
        ActiveTab::Settings => col()
            .key("content")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .scroll(ScrollSpec::default())
            .px(24.0)
            .py(20.0)
            .child(
                col()
                    .w_full()
                    .max_w(620.0)
                    .child(settings_content(s, t, dark, accent, k)),
            ),
    };

    row()
        .key("desktop-shell")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(desktop_sidebar(s, t, accent, k))
        .child(el().w(1.0).h_full().fill(t.separator))
        .child(content_pane)
}

fn mobile_layout(
    s: &State,
    t: tok::Theme,
    dark: bool,
    accent: Color,
    k: &Kit,
    safe_area: [f32; 4],
    keyboard_inset: f32,
) -> El {
    let [top, right, bottom, left] = safe_area;
    let bottom_pad = bottom.max(keyboard_inset);

    let header = row()
        .key("app-header")
        .w_full()
        .center_y()
        .justify_between()
        .gap(8.0)
        .child(
            col()
                .gap(2.0)
                .child(
                    text("Paperless-AI")
                        .font(TextStyle::new(22.0, 600.0))
                        .color(t.text),
                )
                .child(
                    text("Dokumente & Scans direkt verarbeiten")
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        )
        .child(connection_pill(s, k));

    let nav = SegmentedControl::new(&ActiveTab::LABELS, Some(s.tab.as_index()))
        .key("main-tabs")
        .label("Navigation")
        .as_tabs()
        .width(None)
        .on_pick(|s: &mut State, idx: usize, _: &mut Tx| {
            let next = ActiveTab::from_index(idx);
            if next == ActiveTab::Documents {
                s.open_documents_tab();
            } else {
                s.tab = next;
            }
        })
        .build(k);

    let body = match s.tab {
        ActiveTab::Send => col()
            .key("send-tab")
            .w_full()
            .gap(12.0)
            .child(section_card(t, "intake-card", "DOKUMENTE HINZUFÜGEN").child(intake_buttons(t, accent)))
            .child(queue_card(s, t, k, false))
            .child(metadata_card(s, t, accent, k, false))
            .child(send_action_row(s, k))
            .child(status_card(s, t)),
        ActiveTab::Documents => {
            if s.selected_doc_id.is_some() {
                doc_detail_pane(s, t, k, true)
            } else {
                col()
                    .key("docs-tab")
                    .w_full()
                    .gap(12.0)
                    .child(docs_toolbar(s, t, k, true))
                    .child(doc_list_column(s, t, accent, k))
            }
        }
        ActiveTab::Settings => settings_content(s, t, dark, accent, k),
    };

    let inner = col()
        .w_full()
        .max_w(520.0)
        .self_center()
        .gap(14.0)
        .child(header)
        .child(nav)
        .child(body);

    col()
        .key("content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pt(14.0 + top)
        .pr(16.0 + right)
        .pb(20.0 + bottom_pad)
        .pl(16.0 + left)
        .child(inner)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = resolved_dark(s.appearance, cx);
    let t = tok::theme(dark);
    let accent = tok::accent(s.accent_idx, dark);
    let k = Kit::from_palette(PaletteSeed {
        bg: t.bg,
        fg: t.text,
        accent,
    });

    let (win_w, _) = cx.window_size();
    let is_desktop = !cfg!(target_os = "android") && win_w >= DESKTOP_BREAKPOINT;

    let mut root = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(t.bg)
        .on_drop_files(|s: &mut State, paths, _| {
            s.drag_over = false;
            s.enqueue_paths(paths);
        });

    #[cfg(not(target_os = "android"))]
    {
        let maximized = cx.is_maximized();
        let full_screen = cx.is_full_screen();
        root = root
            .child(desktop_titlebar(t, accent, &k, maximized, full_screen))
            .child(el().w_full().h(1.0).fill(t.separator));
    }

    if is_desktop {
        root.child(desktop_layout(s, t, dark, accent, &k))
    } else {
        root.child(mobile_layout(
            s,
            t,
            dark,
            accent,
            &k,
            cx.safe_area(),
            cx.keyboard_inset(),
        ))
    }
}
