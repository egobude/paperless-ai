//! Responsive UI for Paperless-AI Desktop (Windows / Linux) and Android Mobile.
//! - Desktop (`window_size.0 >= 760`): Sidebar + 2-column workspace with native Drag & Drop,
//!   always-visible AI metadata panel, and custom frameless titlebar.
//! - Mobile (`window_size.0 < 760` or Android): Edge-to-edge 1-column tab layout with
//!   safe-area and soft-keyboard insets.

use rune::tok::{self, TextStyle, motion, type_};
use rune::{
    Color, ColorScheme, Cursor, Cx, El, FileDialogOptions, PhotoFilter, PhotoPickerOptions,
    ScrollSpec, SurfaceFit, Tx, col, el, row, text,
};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Field, Kit, PaletteSeed,
    SegmentedControl, Switch, TextInput,
};

use crate::api::{ChatRole, DocumentItem};
use crate::icons;
use crate::state::{
    ACCENT_LABELS, ARCHIVE_CHAT_PROMPTS, ActiveTab, ChatMessage, ChatScope, ConnectionBanner,
    DOC_CHAT_PROMPTS, DOC_SORT_LABELS, ImageLightbox, LIGHTBOX_MAX_ZOOM, QueueStatus,
    QueuedDocument, State, UPLOAD_PRESETS, UploadConfirmation, UploadNoticeKind,
    appearance_from_index, appearance_to_index, format_bytes,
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
        .child(icons::brand_logo(20.0, accent))
        .child(text("Paperless-AI").font(type_::TITLE).color(t.text));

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

#[allow(clippy::too_many_arguments)]
fn icon_action_button(
    key: &'static str,
    label: String,
    icon: El,
    t: tok::Theme,
    accent: Color,
    primary: bool,
    disabled: bool,
    grow: bool,
    height: f32,
    action: fn(&mut State, &mut Tx),
) -> El {
    let fg = if primary { t.knob } else { t.text };
    let bg = if primary { accent } else { t.bg };
    let hover = if primary { accent.alpha(0.88) } else { t.hover };

    let mut btn = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(!disabled)
        .h(height)
        .px(14.0)
        .center()
        .gap(7.0)
        .radius(10.0)
        .fill(bg)
        .motion(motion::SNAPPY)
        .child(icon)
        .child(text(label).font(type_::LABEL).color(fg));

    if !primary {
        btn = btn.border(1.0, t.card_border);
    }
    if grow {
        btn = btn.grow(1.0).min_w(0.0);
    }
    if disabled {
        btn = btn.opacity(0.45);
    } else {
        btn = btn.hover(hover).press(t.press).on_press(action);
    }
    btn
}

fn setup_onboarding_banner(t: tok::Theme, accent: Color, k: &Kit) -> El {
    row()
        .key("setup-banner")
        .w_full()
        .px(16.0)
        .py(14.0)
        .center_y()
        .gap(12.0)
        .radius(14.0)
        .fill(accent.alpha(0.11))
        .border(1.0, accent.alpha(0.45))
        .child(
            el()
                .size(38.0, 38.0)
                .radius(10.0)
                .fill(accent.alpha(0.18))
                .center()
                .child(icons::server(20.0, accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Paperless-AI verbinden")
                        .font(type_::TITLE)
                        .color(t.text),
                )
                .child(
                    text("Server-URL und API-Key einmalig hinterlegen, danach direkt senden & Dokumente ansehen.")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        )
        .child(
            Button::new("Einrichten")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut State| s.tab = ActiveTab::Settings)
                .build(k)
                .key("setup-banner-btn"),
        )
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

fn queue_item_row(
    s: &State,
    doc: &QueuedDocument,
    t: tok::Theme,
    accent: Color,
    k: &Kit,
    uploading: bool,
    is_desktop: bool,
) -> El {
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

    let is_image = doc.mime.starts_with("image/");
    let icon_tile = if let Some(preview) = s.queue_previews.get(&doc_id) {
        el()
            .key(format!("queue-thumb-{doc_id}"))
            .role("button")
            .label(format!("Vorschau von {} vergrößern", doc.name))
            .focusable(true)
            .size(40.0, 40.0)
            .radius(8.0)
            .clip_rounded(8.0)
            .fill(t.card)
            .border(1.0, accent.alpha(0.45))
            .hover(t.hover)
            .press(t.press)
            .pixels_fit(preview.pixels(), SurfaceFit::Fit)
            .on_press(move |s: &mut State| s.open_queue_image_lightbox(doc_id))
    } else if is_image {
        el()
            .key(format!("queue-thumb-{doc_id}"))
            .role("button")
            .label(format!("Vorschau von {} vergrößern", doc.name))
            .focusable(true)
            .size(40.0, 40.0)
            .radius(8.0)
            .fill(accent.alpha(0.12))
            .hover(accent.alpha(0.22))
            .press(t.press)
            .center()
            .on_press(move |s: &mut State| s.open_queue_image_lightbox(doc_id))
            .child(icons::image(18.0, accent))
    } else {
        el()
            .size(36.0, 36.0)
            .radius(8.0)
            .fill(accent.alpha(0.12))
            .center()
            .child(icons::file_text(17.0, accent))
    };

    let short_mime = if doc.mime.contains("pdf") {
        "PDF"
    } else if doc.mime.starts_with("image/") {
        "Bild"
    } else if doc.mime.contains("word") || doc.mime.contains("officedocument") {
        "Office"
    } else {
        "Datei"
    };
    let meta = format!("{} · {short_mime}", format_bytes(doc.size_bytes));
    let mut info_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(doc.name.clone()).font(type_::LABEL).color(t.text).wrap())
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(Badge::new(badge_label).variant(badge_variant).build(k))
                .child(text(meta).font(type_::BODY).color(t.text_secondary)),
        );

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
        .child(icon_tile)
        .child(info_col);

    if !uploading {
        let rm_size = if is_desktop { 32.0 } else { 40.0 };
        let remove = el()
            .key(format!("remove-{doc_id}"))
            .role("button")
            .label(format!("{} entfernen", doc.name))
            .focusable(true)
            .size(rm_size, rm_size)
            .center()
            .radius(8.0)
            .hover(t.hover)
            .press(t.press)
            .on_press(move |s: &mut State| s.remove_queued(doc_id))
            .child(
                text("×")
                    .font(TextStyle::new(16.0, 500.0))
                    .color(t.text_secondary)
                    .a11y_hidden(),
            );
        r = r.child(remove);
    }

    r
}

fn intake_buttons(t: tok::Theme, accent: Color, include_camera: bool) -> El {
    let docs_primary = !include_camera;
    let pick_docs_btn = row()
        .key("pick-docs-btn")
        .role("button")
        .label("Dokumente wählen")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(54.0)
        .px(14.0)
        .py(10.0)
        .center()
        .gap(10.0)
        .radius(12.0)
        .fill(if docs_primary { accent } else { t.bg })
        .border(if docs_primary { 0.0 } else { 1.0 }, t.card_border)
        .hover(if docs_primary { accent.alpha(0.9) } else { t.hover })
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(|_: &mut State, tx: &mut Tx| pick_documents(tx))
        .child(icons::file_plus(19.0, if docs_primary { t.knob } else { accent }))
        .child(
            col()
                .gap(2.0)
                .child(
                    text("Dokumente")
                        .font(type_::TITLE)
                        .color(if docs_primary { t.knob } else { t.text }),
                )
                .child(
                    text("PDF, Scans, Office")
                        .font(type_::BODY)
                        .color(if docs_primary {
                            t.knob.alpha(0.86)
                        } else {
                            t.text_secondary
                        }),
                ),
        );

    let pick_photos_btn = row()
        .key("pick-photos-btn")
        .role("button")
        .label("Fotos wählen")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(54.0)
        .px(14.0)
        .py(10.0)
        .center()
        .gap(10.0)
        .radius(12.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .hover(t.hover)
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(|_: &mut State, tx: &mut Tx| pick_photos(tx))
        .child(icons::image(19.0, accent))
        .child(
            col()
                .gap(2.0)
                .child(text("Fotos / Galerie").font(type_::TITLE).color(t.text))
                .child(
                    text("Belege & Seiten")
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        );

    let secondary_row = row()
        .w_full()
        .gap(10.0)
        .child(pick_docs_btn)
        .child(pick_photos_btn);

    if !include_camera {
        return secondary_row;
    }

    let camera_btn = row()
        .key("pick-camera-btn")
        .role("button")
        .label("Kamera-Scan starten (ohne Speichern)")
        .focusable(true)
        .w_full()
        .min_h(58.0)
        .px(16.0)
        .py(11.0)
        .center_y()
        .gap(12.0)
        .radius(12.0)
        .fill(accent)
        .hover(accent.alpha(0.9))
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State, tx: &mut Tx| s.start_camera_capture(tx))
        .child(icons::camera(22.0, t.knob))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Kamera-Scan (mehrere Seiten)")
                        .font(type_::TITLE)
                        .color(t.knob)
                        .wrap(),
                )
                .child(
                    text("Direkt aufnehmen · nicht in Galerie speichern")
                        .font(type_::BODY)
                        .color(t.knob.alpha(0.88))
                        .wrap(),
                ),
        );

    col().w_full().gap(10.0).child(camera_btn).child(secondary_row)
}

fn drop_zone(s: &State, t: tok::Theme, accent: Color) -> El {
    let active = s.drag_over;
    let fill = if active { accent.alpha(0.14) } else { t.bg };
    let border = if active { accent } else { t.card_border };

    col()
        .key("drop-zone")
        .w_full()
        .min_h(112.0)
        .px(16.0)
        .py(16.0)
        .center()
        .gap(8.0)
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
            el()
                .size(40.0, 40.0)
                .radius(20.0)
                .fill(accent.alpha(if active { 0.28 } else { 0.14 }))
                .center()
                .child(icons::upload_cloud(20.0, accent)),
        )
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

fn queue_card(s: &State, t: tok::Theme, accent: Color, k: &Kit, is_desktop: bool) -> El {
    let mut card = section_card(t, "queue-card", "WARTESCHLANGE");
    if s.queue.is_empty() {
        let hint = if is_desktop {
            "Noch keine Dateien ausgewählt. Ziehe Dateien in das Feld oben oder klicke auf „Dokumente“ (Ctrl+O)."
        } else {
            "Noch keine Dateien ausgewählt. Tippe oben auf „Dokumente“ oder „Fotos / Galerie“."
        };
        card = card.child(text(hint).font(type_::BODY).color(t.text_secondary).wrap());
    } else {
        let mut list = col().w_full().gap(8.0);
        for doc in &s.queue {
            list = list.child(queue_item_row(s, doc, t, accent, k, s.uploading, is_desktop));
        }
        card = card.child(list);
    }
    card
}

fn send_action_row(s: &State, t: tok::Theme, accent: Color) -> El {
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

    let disabled = pending == 0 || s.uploading;
    let mut action_row = row().w_full().center_y().gap(8.0).child(icon_action_button(
        "send-btn",
        send_label,
        icons::send(16.0, t.knob),
        t,
        accent,
        true,
        disabled,
        true,
        44.0,
        |s, _| s.start_upload(),
    ));

    if s.finished_count() > 0 && !s.uploading {
        action_row = action_row.child(icon_action_button(
            "clear-done-btn",
            "Leeren".to_string(),
            icons::trash(15.0, t.text_secondary),
            t,
            accent,
            false,
            false,
            false,
            44.0,
            |s, _| s.clear_finished(),
        ));
    }
    action_row
}

fn metadata_card(s: &State, t: tok::Theme, accent: Color, k: &Kit, always_expanded: bool) -> El {
    let mut header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(icons::sparkles(14.0, accent))
                .child(
                    text("KI-VERARBEITUNG & METADATEN")
                        .font(type_::SECTION)
                        .color(t.text_secondary),
                ),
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
        )
        .child(upload_preset_chips(s, t, accent));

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

fn upload_preset_chips(s: &State, t: tok::Theme, accent: Color) -> El {
    let mut chips = row().key("upload-presets").w_full().center_y().gap(6.0);
    for (idx, preset) in UPLOAD_PRESETS.iter().enumerate() {
        let active = s.active_preset == Some(idx);
        chips = chips.child(
            row()
                .key(format!("preset-{idx}"))
                .role("button")
                .label(format!("Vorlage {}", preset.label))
                .checked(active)
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .h(30.0)
                .px(6.0)
                .center()
                .radius(999.0)
                .fill(if active { accent.alpha(0.18) } else { t.bg })
                .border(1.0, if active { accent } else { t.card_border })
                .hover(t.hover)
                .press(t.press)
                .on_press(move |s: &mut State| s.toggle_upload_preset(idx))
                .child(
                    text(preset.label)
                        .font(TextStyle::new(11.5, if active { 600.0 } else { 500.0 }))
                        .color(if active { accent } else { t.text_secondary }),
                ),
        );
    }

    col()
        .w_full()
        .gap(6.0)
        .child(
            text("SCHNELL-VORLAGEN")
                .font(TextStyle::new(10.5, 600.0))
                .color(t.text_secondary),
        )
        .child(chips)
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
    let (conn_icon, conn_headline, conn_sub, conn_border) = match &s.connection {
        ConnectionBanner::Connected {
            version,
            authenticated: true,
            archive_mode,
        } => (
            icons::check_circle(18.0, Color::srgba_u8(46, 160, 67, 255)),
            format!("Verbunden mit Paperless-AI v{version}"),
            format!("Archiv-Modus: {archive_mode} · API-Key gültig"),
            Color::srgba_u8(46, 160, 67, 130),
        ),
        ConnectionBanner::Connected {
            version,
            authenticated: false,
            ..
        } => (
            icons::alert_circle(18.0, Color::srgba_u8(210, 153, 34, 255)),
            format!("Server v{version} erreichbar, API-Key prüfen"),
            "Bitte gültigen API-Key aus Paperless-AI → Einstellungen → API-Keys einfügen."
                .to_string(),
            Color::srgba_u8(210, 153, 34, 140),
        ),
        ConnectionBanner::Testing => (
            icons::refresh(18.0, accent),
            "Prüfe Verbindung…".to_string(),
            "Kontaktiere Paperless-AI Server…".to_string(),
            accent.alpha(0.5),
        ),
        ConnectionBanner::Error(err) => (
            icons::alert_circle(18.0, Color::srgba_u8(235, 90, 90, 255)),
            "Verbindung fehlgeschlagen".to_string(),
            err.clone(),
            Color::srgba_u8(235, 90, 90, 140),
        ),
        ConnectionBanner::Unconfigured => (
            icons::server(18.0, t.text_secondary),
            "Schnellstart: 1. URL · 2. API-Key · 3. Testen".to_string(),
            "Der API-Key wird sicher im System-Keystore gespeichert.".to_string(),
            t.card_border,
        ),
    };

    let status_banner = row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .center_y()
        .gap(10.0)
        .radius(10.0)
        .fill(t.bg)
        .border(1.0, conn_border)
        .child(conn_icon)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(conn_headline).font(type_::LABEL).color(t.text).wrap())
                .child(
                    text(conn_sub)
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );

    let server_card = section_card(t, "server-card", "PAPERLESS-AI SERVER (STANDALONE)")
        .child(status_banner)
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
                .suffix("In Paperless-AI unter Einstellungen → API-Keys erzeugen.")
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

fn quick_tag_filter_bar(s: &State, t: tok::Theme, accent: Color, compact: bool) -> Option<El> {
    if s.metadata.tags.is_empty() {
        return None;
    }
    let mut tags: Vec<&crate::api::NamedItem> = s.metadata.tags.values().collect();
    tags.sort_by_key(|a| a.name.to_lowercase());

    let active_q = s.doc_search.text.trim();
    let all_active = active_q.is_empty();

    let mut bar = row().key("doc-tag-filters").w_full().center_y().gap(6.0);
    bar = bar.child(
        row()
            .key("tag-filter-all")
            .role("button")
            .label("Alle Dokumente anzeigen")
            .checked(all_active)
            .focusable(true)
            .px(10.0)
            .py(4.0)
            .center_y()
            .radius(999.0)
            .fill(if all_active { accent.alpha(0.18) } else { t.bg })
            .border(1.0, if all_active { accent } else { t.card_border })
            .hover(t.hover)
            .press(t.press)
            .on_press(|s: &mut State| s.filter_by_tag(None))
            .child(
                text("Alle")
                    .font(TextStyle::new(11.5, 500.0))
                    .color(if all_active { accent } else { t.text_secondary }),
            ),
    );

    let max_chips = if compact { 3 } else { 5 };
    for tag in tags.into_iter().take(max_chips) {
        let tag_name = tag.name.clone();
        let expected = if tag_name.contains(' ') {
            format!("tag:\"{tag_name}\"")
        } else {
            format!("tag:{tag_name}")
        };
        let selected = active_q.eq_ignore_ascii_case(&expected);
        let dot_color = tag.color.as_deref().and_then(parse_hex_color);

        let mut chip = row()
            .key(format!("tag-filter-{}", tag.id))
            .role("button")
            .label(format!("Nach Tag {} filtern", tag.name))
            .checked(selected)
            .focusable(true)
            .px(10.0)
            .py(4.0)
            .center_y()
            .gap(5.0)
            .radius(999.0)
            .fill(if selected { accent.alpha(0.18) } else { t.bg })
            .border(1.0, if selected { accent } else { t.card_border })
            .hover(t.hover)
            .press(t.press)
            .on_press(move |s: &mut State| s.filter_by_tag(Some(&tag_name)));

        if let Some(c) = dot_color {
            chip = chip.child(el().size(6.0, 6.0).radius(3.0).fill(c));
        }
        chip = chip.child(
            text(tag.name.clone())
                .font(TextStyle::new(11.5, 500.0))
                .color(if selected { accent } else { t.text_secondary }),
        );
        bar = bar.child(chip);
    }

    Some(bar)
}

fn docs_toolbar(s: &State, t: tok::Theme, accent: Color, k: &Kit, compact: bool) -> El {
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
        .child(icon_action_button(
            "doc-search-btn",
            "Suchen".to_string(),
            icons::search(15.0, t.knob),
            t,
            accent,
            true,
            false,
            false,
            34.0,
            |s, _| s.load_documents(false),
        ));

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

    let refresh_btn = icon_action_button(
        "doc-refresh-btn",
        if s.docs_loading {
            "Lädt…".to_string()
        } else {
            "Aktualisieren".to_string()
        },
        icons::refresh(14.0, t.text_secondary),
        t,
        accent,
        false,
        s.docs_loading,
        false,
        30.0,
        |s, _| s.load_documents(false),
    );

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

    let mut card = col()
        .key("docs-toolbar")
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(search_row)
        .child(controls_row);

    if let Some(tag_bar) = quick_tag_filter_bar(s, t, accent, compact) {
        card = card.child(tag_bar);
    }

    card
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

fn meta_kv_row(icon: El, label: &'static str, value: String, t: tok::Theme) -> El {
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(
            row()
                .w(118.0)
                .center_y()
                .gap(7.0)
                .child(icon)
                .child(text(label).font(type_::BODY).color(t.text_secondary)),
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

fn doc_detail_pane(s: &State, t: tok::Theme, accent: Color, k: &Kit, show_back: bool) -> El {
    let mut pane = col().key("doc-detail-pane").w_full().gap(12.0);

    if show_back {
        let mut back_row = row().w_full().center_y().justify_between().child(
            icon_action_button(
                "doc-back-btn",
                "Übersicht".to_string(),
                icons::arrow_left(15.0, t.text),
                t,
                accent,
                false,
                false,
                false,
                36.0,
                |s, _| {
                    s.selected_doc_id = None;
                    s.file_action_status = None;
                },
            ),
        );
        if let Some(id) = s.selected_doc_id {
            back_row = back_row.child(
                Badge::new(format!("Dokument #{id}"))
                    .variant(BadgeVariant::Neutral)
                    .build(k),
            );
        }
        pane = pane.child(back_row);
    }

    let Some(doc) = s.selected_document_item() else {
        return pane.child(
            col()
                .w_full()
                .px(20.0)
                .py(40.0)
                .center()
                .gap(10.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    el()
                        .size(44.0, 44.0)
                        .radius(12.0)
                        .fill(accent.alpha(0.12))
                        .center()
                        .child(icons::documents(22.0, accent)),
                )
                .child(text("Dokument auswählen").font(type_::TITLE).color(t.text))
                .child(
                    text("Klicke links auf ein Dokument, um Vorschau, Metadaten und erkannten Text anzuzeigen oder die Datei zu öffnen.")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );
    };

    let doc_id = doc.id;
    let detail = s.selected_detail.as_ref().filter(|d| d.item.id == doc_id);

    // Visual preview box (rendered thumbnail from Paperless-AI; click to enlarge in Lightbox)
    let mut preview_box = el()
        .key("doc-preview-img")
        .w_full()
        .h(220.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .center();
    if let Some(img) = s.thumbnails.get(&doc_id) {
        let zoom_pill = row()
            .px(8.0)
            .py(4.0)
            .center_y()
            .gap(5.0)
            .radius(999.0)
            .fill(Color::srgba_u8(15, 23, 42, 200))
            .border(1.0, Color::srgba_u8(255, 255, 255, 45))
            .child(icons::zoom_in(13.0, Color::srgba_u8(255, 255, 255, 240)))
            .child(
                text("Vergrößern")
                    .font(TextStyle::new(11.0, 500.0))
                    .color(Color::srgba_u8(255, 255, 255, 240)),
            );

        preview_box = preview_box
            .role("button")
            .label("Vorschau vergrößern")
            .focusable(true)
            .hover(t.hover)
            .press(t.press)
            .pixels_fit(img.pixels(), SurfaceFit::Fit)
            .on_press(move |s: &mut State| s.open_document_lightbox(doc_id))
            .child(
                col()
                    .w_full()
                    .h_full()
                    .px(10.0)
                    .py(10.0)
                    .child(el().grow(1.0))
                    .child(row().w_full().child(el().grow(1.0)).child(zoom_pill)),
            );
    } else if s.thumb_failed.contains(&doc_id) {
        preview_box = preview_box.child(
            col()
                .center()
                .gap(6.0)
                .child(icons::file_text(24.0, t.text_secondary))
                .child(
                    text("Keine Bildvorschau – mit „Öffnen“ direkt anzeigen")
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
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

    let doc_title_for_chat = doc.title.clone();
    let open_label = if s.file_action_busy {
        "Lade…".to_string()
    } else {
        "Öffnen".to_string()
    };
    let actions_row_1 = row()
        .key("doc-actions-row")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(icon_action_button(
            "doc-open-btn",
            open_label,
            icons::eye(15.0, t.knob),
            t,
            accent,
            true,
            s.file_action_busy,
            true,
            38.0,
            |s, _| s.open_selected_document_file(),
        ))
        .child(icon_action_button(
            "doc-save-btn",
            "Speichern".to_string(),
            icons::download(15.0, t.text),
            t,
            accent,
            false,
            s.file_action_busy,
            false,
            38.0,
            |s, tx| s.save_selected_document_file(tx),
        ));

    let chat_doc_btn = row()
        .key("doc-chat-btn")
        .role("button")
        .label("KI-Chat zu diesem Dokument starten")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(36.0)
        .px(12.0)
        .center()
        .gap(7.0)
        .radius(10.0)
        .fill(accent.alpha(0.12))
        .border(1.0, accent.alpha(0.45))
        .hover(accent.alpha(0.20))
        .press(t.press)
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State| {
            s.start_chat_for_document(doc_id, doc_title_for_chat.clone());
        })
        .child(icons::chat(15.0, accent))
        .child(text("KI-Chat zum Dokument").font(type_::LABEL).color(accent));

    let actions_row_2 = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(chat_doc_btn)
        .child(icon_action_button(
            "doc-web-btn",
            "Web-UI".to_string(),
            icons::external_link(14.0, t.text),
            t,
            accent,
            false,
            false,
            false,
            36.0,
            |s, tx| s.open_selected_in_browser(tx),
        ));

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
        .child(actions_row_1)
        .child(actions_row_2);

    if let Some(msg) = &s.file_action_status {
        top_card = top_card.child(
            text(msg.clone())
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    }

    // Metadata card with inline edit mode (PATCH /api/documents/:id)
    let mut meta_header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text("METADATEN")
                .font(type_::SECTION)
                .color(t.text_secondary),
        );
    if !s.editing_doc {
        meta_header = meta_header.child(icon_action_button(
            "doc-edit-btn",
            "Bearbeiten".to_string(),
            icons::edit(13.0, t.text_secondary),
            t,
            accent,
            false,
            false,
            false,
            28.0,
            |s, _| s.begin_edit_document(),
        ));
    }

    let mut meta_card = col()
        .key("doc-meta-card")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, if s.editing_doc { accent.alpha(0.6) } else { t.card_border })
        .child(meta_header);

    if s.editing_doc {
        meta_card = meta_card
            .child(
                Field::new()
                    .label("Titel")
                    .control(
                        TextInput::new(&s.edit_title)
                            .label("Dokumenttitel")
                            .placeholder("Titel eingeben")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.edit_title)
                            .on_submit(|s: &mut State, _: &mut Tx| s.save_edit_document())
                            .build(k)
                            .key("edit-title-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Korrespondent")
                    .control(
                        TextInput::new(&s.edit_correspondent)
                            .label("Korrespondent")
                            .placeholder("z. B. Stadtwerke (leer = entfernen)")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.edit_correspondent)
                            .build(k)
                            .key("edit-corr-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Dokumenttyp")
                    .control(
                        TextInput::new(&s.edit_doc_type)
                            .label("Dokumenttyp")
                            .placeholder("z. B. Rechnung")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.edit_doc_type)
                            .build(k)
                            .key("edit-type-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Erstellt am (JJJJ-MM-TT)")
                    .control(
                        TextInput::new(&s.edit_created)
                            .label("Erstellungsdatum")
                            .placeholder("2026-03-14")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.edit_created)
                            .build(k)
                            .key("edit-created-input"),
                    )
                    .build(k),
            )
            .child(
                Field::new()
                    .label("Tags (kommagetrennt)")
                    .control(
                        TextInput::new(&s.edit_tags)
                            .label("Tags")
                            .placeholder("z. B. Steuer, Energie")
                            .width(None)
                            .on_edit(|s: &mut State| &mut s.edit_tags)
                            .on_submit(|s: &mut State, _: &mut Tx| s.save_edit_document())
                            .build(k)
                            .key("edit-tags-input"),
                    )
                    .build(k),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(icon_action_button(
                        "doc-edit-save-btn",
                        if s.edit_saving {
                            "Speichert…".to_string()
                        } else {
                            "Speichern".to_string()
                        },
                        icons::check(15.0, t.knob),
                        t,
                        accent,
                        true,
                        s.edit_saving,
                        true,
                        36.0,
                        |s, _| s.save_edit_document(),
                    ))
                    .child(icon_action_button(
                        "doc-edit-cancel-btn",
                        "Abbrechen".to_string(),
                        el().size(0.0, 0.0),
                        t,
                        accent,
                        false,
                        s.edit_saving,
                        false,
                        36.0,
                        |s, _| s.cancel_edit_document(),
                    )),
            );
    } else {
        if let Some(cid) = doc.correspondent {
            meta_card = meta_card.child(meta_kv_row(
                icons::user(14.0, t.text_secondary),
                "Korrespondent",
                s.metadata.correspondent_name(cid),
                t,
            ));
        }
        if let Some(dtid) = doc.document_type {
            meta_card = meta_card.child(meta_kv_row(
                icons::tag(14.0, t.text_secondary),
                "Dokumenttyp",
                s.metadata.document_type_name(dtid),
                t,
            ));
        }
        if let Some(created) = short_date(doc.created.as_deref()) {
            meta_card = meta_card.child(meta_kv_row(
                icons::calendar(14.0, t.text_secondary),
                "Erstellt",
                created.to_string(),
                t,
            ));
        }
        if let Some(added) = short_date(doc.added.as_deref()) {
            meta_card = meta_card.child(meta_kv_row(
                icons::calendar(14.0, t.text_secondary),
                "Hinzugefügt",
                added.to_string(),
                t,
            ));
        }
        if let Some(pages) = doc.page_count {
            meta_card = meta_card.child(meta_kv_row(
                icons::documents(14.0, t.text_secondary),
                "Seiten",
                pages.to_string(),
                t,
            ));
        }
        if let Some(fname) = &doc.original_file_name {
            meta_card = meta_card.child(meta_kv_row(
                icons::file_text(14.0, t.text_secondary),
                "Datei",
                fname.clone(),
                t,
            ));
        }
        if let Some(pills) = tag_pills_row(s, &doc.tags, t, 12) {
            meta_card = meta_card
                .child(el().w_full().h(1.0).fill(t.separator))
                .child(pills);
        }
    }

    // OCR / extracted text card with 1-click Copy button
    let has_ocr = detail.is_some_and(|d| !d.content.trim().is_empty());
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

    let mut ocr_header = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text("ERKANNTER TEXT (OCR)")
                .font(type_::SECTION)
                .color(t.text_secondary),
        );
    if has_ocr {
        ocr_header = ocr_header.child(icon_action_button(
            "doc-copy-ocr-btn",
            "Kopieren".to_string(),
            icons::copy(13.0, t.text_secondary),
            t,
            accent,
            false,
            false,
            false,
            28.0,
            |s, tx| s.copy_selected_ocr_text(tx),
        ));
    }

    let ocr_card = col()
        .key("doc-ocr-card")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(ocr_header)
        .child(text(ocr_body).font(type_::BODY).color(t.text).wrap());

    pane.child(top_card).child(meta_card).child(ocr_card)
}

fn chat_message_bubble(msg: &ChatMessage, t: tok::Theme, accent: Color, k: &Kit, is_desktop: bool) -> El {
    let msg_id = msg.id;
    match msg.role {
        ChatRole::User => {
            let max_w = if is_desktop { 520.0 } else { 310.0 };
            let bubble = col()
                .key(format!("chat-msg-{msg_id}"))
                .max_w(max_w)
                .px(14.0)
                .py(10.0)
                .radius(14.0)
                .fill(accent.alpha(0.18))
                .border(1.0, accent.alpha(0.45))
                .child(text(msg.content.clone()).font(type_::BODY).color(t.text).wrap());

            row()
                .w_full()
                .child(el().grow(1.0))
                .child(bubble)
        }
        ChatRole::Assistant => {
            let mut header_left = row()
                .center_y()
                .gap(6.0)
                .child(icons::sparkles(14.0, accent))
                .child(text("Paperless-AI").font(type_::LABEL).color(t.text));
            if let Some(model) = &msg.model {
                header_left = header_left.child(
                    Badge::new(model.clone())
                        .variant(BadgeVariant::Subtle)
                        .build(k),
                );
            } else if msg.streaming {
                header_left = header_left.child(
                    Badge::new("Schreibt…")
                        .variant(BadgeVariant::Accent)
                        .build(k),
                );
            }

            let mut header = row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(8.0)
                .child(header_left);

            if !msg.streaming && !msg.content.trim().is_empty() {
                let copy_btn = row()
                    .key(format!("chat-copy-{msg_id}"))
                    .role("button")
                    .label("Antwort kopieren")
                    .focusable(true)
                    .h(26.0)
                    .px(8.0)
                    .center()
                    .gap(5.0)
                    .radius(7.0)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .hover(t.hover)
                    .press(t.press)
                    .on_press(move |s: &mut State, tx: &mut Tx| s.copy_chat_message(msg_id, tx))
                    .child(icons::copy(12.0, t.text_secondary))
                    .child(
                        text("Kopieren")
                            .font(TextStyle::new(11.0, 500.0))
                            .color(t.text_secondary),
                    );
                header = header.child(copy_btn);
            }

            let body = if let Some(err) = &msg.error {
                text(err.clone())
                    .font(type_::BODY)
                    .color(Color::srgb_u8(235, 90, 90))
                    .wrap()
            } else if msg.content.trim().is_empty() && msg.streaming {
                text("Durchsucht dein Archiv und formuliert eine Antwort…")
                    .font(type_::BODY)
                    .color(t.text_secondary)
                    .wrap()
            } else {
                text(msg.content.clone())
                    .font(type_::BODY)
                    .color(t.text)
                    .wrap()
            };

            let mut card = col()
                .key(format!("chat-msg-{msg_id}"))
                .w_full()
                .max_w(if is_desktop { 640.0 } else { 520.0 })
                .px(14.0)
                .py(12.0)
                .gap(8.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(header)
                .child(body);

            if !msg.sources.is_empty() {
                let mut sources_col = col().w_full().gap(6.0).pt(4.0).child(
                    text("QUELLEN")
                        .font(TextStyle::new(10.5, 600.0))
                        .color(t.text_secondary),
                );
                for src in &msg.sources {
                    let doc_id = src.document_id;
                    let mut sub_parts = Vec::new();
                    if let Some(c) = &src.correspondent {
                        sub_parts.push(c.clone());
                    }
                    if let Some(d) = short_date(src.created.as_deref()) {
                        sub_parts.push(d.to_string());
                    }
                    let sub_line = sub_parts.join(" · ");

                    let mut src_info = col().grow(1.0).min_w(0.0).gap(2.0).child(
                        text(format!("[{}] {}", src.n, src.title))
                            .font(type_::LABEL)
                            .color(t.text)
                            .wrap(),
                    );
                    if !sub_line.is_empty() {
                        src_info = src_info.child(
                            text(sub_line)
                                .font(TextStyle::new(11.5, 400.0))
                                .color(t.text_secondary),
                        );
                    }

                    sources_col = sources_col.child(
                        row()
                            .key(format!("chat-source-{msg_id}-{doc_id}"))
                            .role("button")
                            .label(format!("Quelle {} öffnen", src.title))
                            .focusable(true)
                            .w_full()
                            .px(10.0)
                            .py(8.0)
                            .center_y()
                            .gap(8.0)
                            .radius(10.0)
                            .fill(t.bg)
                            .border(1.0, t.card_border)
                            .hover(t.hover)
                            .press(t.press)
                            .on_press(move |s: &mut State| s.open_chat_source_document(doc_id))
                            .child(icons::documents(15.0, accent))
                            .child(src_info)
                            .child(
                                text("Öffnen →")
                                    .font(TextStyle::new(11.5, 500.0))
                                    .color(accent),
                            ),
                    );
                }
                card = card
                    .child(el().w_full().h(1.0).fill(t.separator))
                    .child(sources_col);
            }

            row().w_full().child(card)
        }
    }
}

fn chat_workspace(s: &State, t: tok::Theme, accent: Color, k: &Kit, is_desktop: bool) -> El {
    let (title_text, subtitle_text, is_doc_scope) = match &s.chat_scope {
        ChatScope::Archive => (
            "KI-Chat · Gesamtes Archiv".to_string(),
            "Stelle Fragen über alle deine Paperless-AI-Dokumente (RAG).".to_string(),
            false,
        ),
        ChatScope::Document { id, title } => (
            format!("Dokument-Chat (#{id})"),
            title.clone(),
            true,
        ),
    };

    let mut header_actions = row().center_y().gap(6.0);
    if is_doc_scope {
        header_actions = header_actions.child(icon_action_button(
            "chat-scope-archive-btn",
            "Archiv".to_string(),
            icons::arrow_left(13.0, t.text),
            t,
            accent,
            false,
            s.chat_streaming,
            false,
            30.0,
            |s, _| s.switch_chat_to_archive(),
        ));
    }
    if !s.chat_messages.is_empty() {
        header_actions = header_actions.child(icon_action_button(
            "chat-clear-btn",
            "Neu".to_string(),
            icons::trash(13.0, t.text_secondary),
            t,
            accent,
            false,
            s.chat_streaming,
            false,
            30.0,
            |s, _| s.clear_chat(),
        ));
    }

    let header_card = row()
        .key("chat-header")
        .w_full()
        .px(14.0)
        .py(12.0)
        .center_y()
        .gap(10.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            el()
                .size(34.0, 34.0)
                .radius(10.0)
                .fill(accent.alpha(0.14))
                .center()
                .child(icons::sparkles(18.0, accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title_text).font(type_::TITLE).color(t.text).wrap())
                .child(
                    text(subtitle_text)
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        )
        .child(header_actions);

    let mut feed_inner = col().key("chat-feed-inner").w_full().gap(10.0);

    if !s.is_configured() {
        feed_inner = feed_inner.child(setup_onboarding_banner(t, accent, k));
    } else if s.chat_messages.is_empty() {
        let prompts: &[&str] = if is_doc_scope {
            &DOC_CHAT_PROMPTS
        } else {
            &ARCHIVE_CHAT_PROMPTS
        };
        let mut starter_col = col().w_full().gap(8.0);
        for (idx, &prompt) in prompts.iter().enumerate() {
            starter_col = starter_col.child(
                row()
                    .key(format!("chat-starter-{idx}"))
                    .role("button")
                    .label(prompt)
                    .focusable(true)
                    .w_full()
                    .px(14.0)
                    .py(11.0)
                    .center_y()
                    .justify_between()
                    .gap(10.0)
                    .radius(12.0)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .hover(t.hover)
                    .press(t.press)
                    .on_press(move |s: &mut State| s.send_chat_prompt(prompt))
                    .child(
                        text(prompt)
                            .font(type_::LABEL)
                            .color(t.text)
                            .wrap()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(icons::send(14.0, accent)),
            );
        }

        feed_inner = feed_inner.child(
            col()
                .key("chat-welcome")
                .w_full()
                .px(18.0)
                .py(22.0)
                .gap(14.0)
                .radius(14.0)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    row()
                        .center_y()
                        .gap(10.0)
                        .child(
                            el()
                                .size(38.0, 38.0)
                                .radius(10.0)
                                .fill(accent.alpha(0.14))
                                .center()
                                .child(icons::chat(20.0, accent)),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(
                                    text(if is_doc_scope {
                                        "Fragen zu diesem Dokument stellen"
                                    } else {
                                        "Frag dein Paperless-AI Archiv"
                                    })
                                    .font(type_::TITLE)
                                    .color(t.text),
                                )
                                .child(
                                    text("Die KI antwortet direkt aus deinen Dokumenten inkl. anklickbaren Quellen.")
                                        .font(type_::BODY)
                                        .color(t.text_secondary)
                                        .wrap(),
                                ),
                        ),
                )
                .child(starter_col),
        );
    } else {
        for msg in &s.chat_messages {
            feed_inner = feed_inner.child(chat_message_bubble(msg, t, accent, k, is_desktop));
        }
    }

    let feed_scroll = col()
        .key("chat-feed")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .pr(2.0)
        .child(feed_inner);

    let placeholder = if is_doc_scope {
        "Frage zum Dokument stellen…"
    } else {
        "Frage an dein Archiv stellen…"
    };
    let can_send = !s.chat_streaming && !s.chat_input.text.trim().is_empty();

    let mut composer = col()
        .key("chat-composer")
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border);

    if let Some(status) = &s.chat_status {
        composer = composer.child(
            text(status.clone())
                .font(TextStyle::new(11.5, 400.0))
                .color(t.text_secondary)
                .wrap(),
        );
    }

    composer = composer.child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                TextInput::new(&s.chat_input)
                    .label("Chat-Nachricht")
                    .placeholder(placeholder)
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.chat_input)
                    .on_submit(|s: &mut State, _: &mut Tx| s.send_chat_message())
                    .build(k)
                    .key("chat-input")
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(icon_action_button(
                "chat-send-btn",
                if s.chat_streaming {
                    "…".to_string()
                } else {
                    "Senden".to_string()
                },
                icons::send(15.0, t.knob),
                t,
                accent,
                true,
                !can_send,
                false,
                36.0,
                |s, _| s.send_chat_message(),
            )),
    );

    col()
        .key("chat-workspace")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(header_card)
        .child(feed_scroll)
        .child(composer)
}

fn desktop_sidebar(s: &State, t: tok::Theme, accent: Color, k: &Kit) -> El {
    let nav_item = |key: &'static str,
                    label: &'static str,
                    target: ActiveTab,
                    icon: fn(f32, Color) -> El,
                    badge: Option<usize>| {
        let active = s.tab == target;
        let fg = if active { accent } else { t.text };
        let icon_fg = if active { accent } else { t.text_secondary };
        let mut r = row()
            .key(key)
            .role("tab")
            .label(label)
            .checked(active)
            .focusable(true)
            .w_full()
            .h(38.0)
            .px(11.0)
            .center_y()
            .justify_between()
            .radius(9.0)
            .fill(if active { accent.alpha(0.15) } else { Color::TRANSPARENT })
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
                row()
                    .center_y()
                    .gap(10.0)
                    .child(icon(17.0, icon_fg))
                    .child(text(label).font(type_::LABEL).color(fg)),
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
        .w(234.0)
        .h_full()
        .px(14.0)
        .py(18.0)
        .gap(14.0)
        .fill(t.card)
        .child(
            row()
                .center_y()
                .gap(10.0)
                .child(icons::brand_logo(32.0, accent))
                .child(
                    col()
                        .gap(1.0)
                        .child(
                            text("Paperless-AI")
                                .font(TextStyle::new(17.0, 600.0))
                                .color(t.text),
                        )
                        .child(
                            text("Dokumente & KI-Archiv")
                                .font(TextStyle::new(11.5, 400.0))
                                .color(t.text_secondary),
                        ),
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
                    icons::upload_cloud,
                    Some(s.pending_count()),
                ))
                .child(nav_item(
                    "nav-documents",
                    "Dokumente",
                    ActiveTab::Documents,
                    icons::documents,
                    s.docs_total.map(|c| c as usize),
                ))
                .child(nav_item(
                    "nav-chat",
                    "KI-Chat",
                    ActiveTab::Chat,
                    icons::chat,
                    None,
                ))
                .child(nav_item(
                    "nav-settings",
                    "Einstellungen",
                    ActiveTab::Settings,
                    icons::settings,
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
                .child(text("Ctrl+K  KI-Chat").font(type_::BODY).color(t.text_secondary))
                .child(text("Ctrl+R  Aktualisieren").font(type_::BODY).color(t.text_secondary))
                .child(text("Ctrl+,  Einstellungen").font(type_::BODY).color(t.text_secondary)),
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
                .child(doc_detail_pane(s, t, accent, k, false));

            col()
                .key("content")
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .h_full()
                .px(24.0)
                .py(18.0)
                .gap(14.0)
                .child(docs_toolbar(s, t, accent, k, false))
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
            let mut left_col = col()
                .key("desktop-send-left")
                .grow(1.0)
                .min_w(0.0)
                .gap(14.0);
            if !s.is_configured() {
                left_col = left_col.child(setup_onboarding_banner(t, accent, k));
            }
            left_col = left_col
                .child(
                    section_card(t, "intake-card", "DOKUMENTE HINZUFÜGEN")
                        .child(drop_zone(s, t, accent))
                        .child(intake_buttons(t, accent, false)),
                )
                .child(queue_card(s, t, accent, k, true))
                .child(send_action_row(s, t, accent));

            let mut right_col = col()
                .key("desktop-send-right")
                .w(320.0)
                .gap(14.0)
                .child(metadata_card(s, t, accent, k, true));
            if !s.recent_uploads.is_empty() || s.uploading || !s.queue.is_empty() {
                right_col = right_col.child(status_card(s, t));
            }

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
        ActiveTab::Chat => col()
            .key("content")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .px(24.0)
            .py(18.0)
            .child(
                col()
                    .w_full()
                    .max_w(780.0)
                    .h_full()
                    .min_h(0.0)
                    .child(chat_workspace(s, t, accent, k, true)),
            ),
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

fn mobile_bottom_nav(s: &State, t: tok::Theme, accent: Color, bottom_inset: f32) -> El {
    let tab_btn = |key: &'static str,
                   label: &'static str,
                   target: ActiveTab,
                   icon: fn(f32, Color) -> El,
                   badge: Option<usize>| {
        let active = s.tab == target;
        let fg = if active { accent } else { t.text_secondary };
        let mut icon_row = row().center().gap(4.0).child(icon(20.0, fg));
        if let Some(count) = badge.filter(|&c| c > 0) {
            icon_row = icon_row.child(
                el()
                    .px(5.0)
                    .py(1.0)
                    .radius(999.0)
                    .fill(accent)
                    .child(
                        text(count.to_string())
                            .font(TextStyle::new(10.0, 600.0))
                            .color(t.knob),
                    ),
            );
        }

        col()
            .key(key)
            .role("tab")
            .label(label)
            .checked(active)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h(54.0)
            .center()
            .gap(3.0)
            .radius(10.0)
            .fill(if active { accent.alpha(0.12) } else { Color::TRANSPARENT })
            .hover(t.hover)
            .press(t.press)
            .on_press(move |s: &mut State| {
                if target == ActiveTab::Documents {
                    s.open_documents_tab();
                } else {
                    s.tab = target;
                }
            })
            .child(icon_row)
            .child(
                text(label)
                    .font(TextStyle::new(11.0, if active { 600.0 } else { 500.0 }))
                    .color(fg),
            )
    };

    col()
        .key("mobile-bottom-nav")
        .w_full()
        .fill(t.card)
        .child(el().w_full().h(1.0).fill(t.separator))
        .child(
            row()
                .w_full()
                .px(10.0)
                .pt(6.0)
                .pb(8.0 + bottom_inset)
                .gap(6.0)
                .child(tab_btn(
                    "mob-nav-send",
                    "Senden",
                    ActiveTab::Send,
                    icons::upload_cloud,
                    Some(s.pending_count()),
                ))
                .child(tab_btn(
                    "mob-nav-docs",
                    "Dokumente",
                    ActiveTab::Documents,
                    icons::documents,
                    None,
                ))
                .child(tab_btn(
                    "mob-nav-chat",
                    "Chat",
                    ActiveTab::Chat,
                    icons::chat,
                    None,
                ))
                .child(tab_btn(
                    "mob-nav-settings",
                    "Einstellungen",
                    ActiveTab::Settings,
                    icons::settings,
                    None,
                )),
        )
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
    let keyboard_open = keyboard_inset > 40.0;

    let header = row()
        .key("app-header")
        .w_full()
        .center_y()
        .justify_between()
        .gap(8.0)
        .child(
            row()
                .center_y()
                .gap(10.0)
                .child(icons::brand_logo(30.0, accent))
                .child(
                    col()
                        .gap(1.0)
                        .child(
                            text("Paperless-AI")
                                .font(TextStyle::new(19.0, 600.0))
                                .color(t.text),
                        )
                        .child(
                            text("Dokumente & KI-Archiv")
                                .font(TextStyle::new(12.0, 400.0))
                                .color(t.text_secondary),
                        ),
                ),
        )
        .child(connection_pill(s, k));

    let main_area = if s.tab == ActiveTab::Chat {
        col()
            .key("content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pt(12.0 + top)
            .pr(16.0 + right)
            .pb(if keyboard_open {
                12.0 + keyboard_inset
            } else {
                12.0
            })
            .pl(16.0 + left)
            .gap(12.0)
            .child(header)
            .child(chat_workspace(s, t, accent, k, false))
    } else {
        let body = match s.tab {
            ActiveTab::Send => {
                let mut c = col().key("send-tab").w_full().gap(12.0);
                if !s.is_configured() {
                    c = c.child(setup_onboarding_banner(t, accent, k));
                }
                c = c
                    .child(
                        section_card(t, "intake-card", "DOKUMENTE HINZUFÜGEN")
                            .child(intake_buttons(t, accent, true)),
                    )
                    .child(queue_card(s, t, accent, k, false))
                    .child(metadata_card(s, t, accent, k, false))
                    .child(send_action_row(s, t, accent));
                if !s.recent_uploads.is_empty() || s.uploading || !s.queue.is_empty() {
                    c = c.child(status_card(s, t));
                }
                c
            }
            ActiveTab::Documents => {
                if s.selected_doc_id.is_some() {
                    doc_detail_pane(s, t, accent, k, true)
                } else {
                    col()
                        .key("docs-tab")
                        .w_full()
                        .gap(12.0)
                        .child(docs_toolbar(s, t, accent, k, true))
                        .child(doc_list_column(s, t, accent, k))
                }
            }
            ActiveTab::Settings => settings_content(s, t, dark, accent, k),
            ActiveTab::Chat => unreachable!(),
        };

        let inner = col()
            .w_full()
            .max_w(520.0)
            .self_center()
            .gap(14.0)
            .child(header)
            .child(body);

        col()
            .key("content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .pt(12.0 + top)
            .pr(16.0 + right)
            .pb(if keyboard_open {
                16.0 + keyboard_inset
            } else {
                16.0
            })
            .pl(16.0 + left)
            .child(inner)
    };

    let mut shell = col()
        .key("mobile-shell")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(main_area);
    if !keyboard_open {
        shell = shell.child(mobile_bottom_nav(s, t, accent, bottom));
    }
    shell
}

fn image_lightbox_overlay(
    lb: &ImageLightbox,
    t: tok::Theme,
    accent: Color,
    win_size: (f32, f32),
    safe_area: [f32; 4],
    is_desktop: bool,
) -> El {
    let [top_inset, right_inset, bottom_inset, left_inset] = safe_area;
    let white = Color::srgba_u8(248, 250, 252, 255);
    let muted = Color::srgba_u8(180, 190, 204, 255);
    let bar_bg = Color::srgba_u8(20, 24, 30, 235);
    let bar_border = Color::srgba_u8(255, 255, 255, 30);
    let ctrl_bg = Color::srgba_u8(36, 42, 52, 240);
    let ctrl_hover = Color::srgba_u8(54, 63, 78, 245);

    let zoom_pct = format!("{}%", (lb.zoom * 100.0).round() as u32);
    let can_zoom_out = lb.zoom > 1.01;
    let can_zoom_in = lb.zoom < LIGHTBOX_MAX_ZOOM - 0.01;
    let btn_h = if is_desktop { 34.0 } else { 40.0 };
    let btn_px = if is_desktop { 10.0 } else { 12.0 };

    let lb_btn = |key: &'static str,
                  label: &'static str,
                  icon: El,
                  text_label: Option<String>,
                  disabled: bool,
                  action: fn(&mut State)| {
        let mut b = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(!disabled)
            .h(btn_h)
            .px(btn_px)
            .center()
            .gap(6.0)
            .radius(10.0)
            .fill(ctrl_bg)
            .border(1.0, bar_border)
            .child(icon);
        if let Some(txt) = text_label {
            b = b.child(text(txt).font(type_::LABEL).color(white));
        }
        if disabled {
            b.opacity(0.4)
        } else {
            b.hover(ctrl_hover).press(t.press).on_press(action)
        }
    };

    let mut title_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(lb.title.clone()).font(type_::TITLE).color(white).wrap());
    if lb.loading_full {
        title_col = title_col.child(
            text("Lade Originalauflösung…")
                .font(TextStyle::new(11.5, 400.0))
                .color(accent),
        );
    } else if let Some(sub) = &lb.subtitle {
        title_col = title_col.child(
            text(sub.clone())
                .font(TextStyle::new(11.5, 400.0))
                .color(muted),
        );
    }

    let top_bar = row()
        .key("lightbox-header")
        .w_full()
        .pt(12.0 + top_inset)
        .pb(12.0)
        .pl(16.0 + left_inset)
        .pr(16.0 + right_inset)
        .center_y()
        .gap(10.0)
        .fill(bar_bg)
        .child(title_col)
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(lb_btn(
                    "lightbox-zoom-out",
                    "Verkleinern",
                    icons::zoom_out(16.0, white),
                    None,
                    !can_zoom_out,
                    State::zoom_lightbox_out,
                ))
                .child(
                    row()
                        .key("lightbox-zoom-reset")
                        .role("button")
                        .label("Zoom zurücksetzen")
                        .focusable(true)
                        .h(btn_h)
                        .px(btn_px)
                        .center()
                        .radius(10.0)
                        .fill(ctrl_bg)
                        .border(1.0, bar_border)
                        .hover(ctrl_hover)
                        .press(t.press)
                        .on_press(State::reset_lightbox_zoom)
                        .child(text(zoom_pct).font(type_::LABEL).color(white)),
                )
                .child(lb_btn(
                    "lightbox-zoom-in",
                    "Vergrößern",
                    icons::zoom_in(16.0, white),
                    None,
                    !can_zoom_in,
                    State::zoom_lightbox_in,
                ))
                .child(lb_btn(
                    "lightbox-close-btn",
                    "Schließen",
                    icons::close(16.0, white),
                    None,
                    false,
                    State::close_lightbox,
                )),
        );

    let (win_w, win_h) = win_size;
    let fallback_stage = [
        (win_w - left_inset - right_inset).max(240.0),
        (win_h - top_inset - bottom_inset - 128.0).max(240.0),
    ];
    let stage_size = lb.effective_stage_size(fallback_stage);
    let [fit_w, fit_h] = lb.fitted_size_for(stage_size);
    let draw_w = fit_w * lb.zoom;
    let draw_h = fit_h * lb.zoom;
    let draw_x = (stage_size[0] - draw_w) * 0.5;
    let draw_y = (stage_size[1] - draw_h) * 0.5;
    let img_radius = if lb.is_zoomed() { 4.0 } else { 10.0 };

    let mut stage = el()
        .key("lightbox-stage")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .on_layout_tx(State::observe_lightbox_stage)
        .on_drag(State::handle_lightbox_drag)
        .touch_drags_at_once()
        .on_magnify(State::handle_lightbox_magnify)
        .on_wheel(State::handle_lightbox_wheel)
        .child(
            el()
                .key("lightbox-image")
                .absolute(draw_x, draw_y)
                .size(draw_w, draw_h)
                .live_offset(&lb.pan_live)
                .instant_changes()
                .radius(img_radius)
                .clip_rounded(img_radius)
                .pixels_fit(lb.image.pixels(), SurfaceFit::Fit),
        );
    if is_desktop && lb.is_zoomed() {
        stage = stage.cursor(if lb.drag_last.is_some() {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        });
    }

    let hint_text = if is_desktop {
        "Mausrad / Pinch: Zoom · Ziehen: Bewegen · Doppelklick: 2,5× · Esc: Zurück"
    } else {
        "2 Finger: Zoom · Ziehen: Bewegen · Doppeltipp: 2,5×"
    };

    let mut footer = row()
        .key("lightbox-footer")
        .w_full()
        .pt(10.0)
        .pb(12.0 + bottom_inset)
        .pl(16.0 + left_inset)
        .pr(16.0 + right_inset)
        .center_y()
        .justify_between()
        .gap(10.0)
        .fill(bar_bg)
        .child(
            text(hint_text)
                .font(TextStyle::new(11.5, 400.0))
                .color(muted)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        );

    if lb.doc_id.is_some() {
        footer = footer.child(
            row()
                .key("lightbox-open-file-btn")
                .role("button")
                .label("Originaldatei öffnen")
                .focusable(true)
                .h(if is_desktop { 32.0 } else { 38.0 })
                .px(12.0)
                .center()
                .gap(6.0)
                .radius(9.0)
                .fill(accent)
                .hover(accent.alpha(0.88))
                .press(t.press)
                .on_press(|s: &mut State| {
                    s.close_lightbox();
                    s.open_selected_document_file();
                })
                .child(icons::eye(14.0, t.knob))
                .child(text("Datei öffnen").font(type_::LABEL).color(t.knob)),
        );
    }

    col()
        .key("image-lightbox")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(Color::srgba_u8(8, 10, 14, 240))
        .on_wheel(|_: &mut State, _, _| true)
        .child(top_bar)
        .child(el().w_full().h(1.0).fill(bar_border))
        .child(stage)
        .child(el().w_full().h(1.0).fill(bar_border))
        .child(footer)
}

fn upload_confirmation_toast(
    conf: &UploadConfirmation,
    t: tok::Theme,
    dark: bool,
    win_size: (f32, f32),
    safe_area: [f32; 4],
    is_desktop: bool,
) -> El {
    let [top_inset, right_inset, _bottom_inset, left_inset] = safe_area;
    let (tone, icon_el) = match conf.kind {
        UploadNoticeKind::Success => {
            let green = if dark {
                Color::srgba_u8(34, 197, 94, 255)
            } else {
                Color::srgba_u8(22, 163, 74, 255)
            };
            (green, icons::check(17.0, Color::WHITE))
        }
        UploadNoticeKind::Partial => {
            let amber = if dark {
                Color::srgba_u8(245, 158, 11, 255)
            } else {
                Color::srgba_u8(217, 119, 6, 255)
            };
            (amber, icons::check(17.0, Color::WHITE))
        }
        UploadNoticeKind::Error => {
            let red = if dark {
                Color::srgba_u8(239, 68, 68, 255)
            } else {
                Color::srgba_u8(220, 38, 38, 255)
            };
            (red, icons::close(15.0, Color::WHITE))
        }
    };

    let (win_w, _) = win_size;
    let titlebar_h = if cfg!(target_os = "android") { 0.0 } else { 40.0 };
    let (x, y, width) = if is_desktop {
        let w = 430.0_f32.min((win_w - 32.0).max(260.0));
        ((win_w - w - 18.0).max(16.0), 12.0 + titlebar_h, w)
    } else {
        let w = (win_w - left_inset - right_inset - 24.0).max(240.0);
        (12.0 + left_inset, 12.0 + top_inset + titlebar_h, w)
    };

    let card_bg = if dark {
        Color::srgba_u8(24, 30, 38, 250)
    } else {
        Color::srgba_u8(255, 255, 255, 252)
    };

    let badge = el()
        .size(34.0, 34.0)
        .radius(17.0)
        .fill(tone)
        .center()
        .child(icon_el);

    let mut actions = row().center_y().gap(6.0);
    if conf.kind != UploadNoticeKind::Error {
        actions = actions.child(
            row()
                .key("upload-confirm-open-btn")
                .role("button")
                .label("Hochgeladene Dokumente ansehen")
                .focusable(true)
                .h(if is_desktop { 30.0 } else { 34.0 })
                .px(10.0)
                .center()
                .gap(5.0)
                .radius(8.0)
                .fill(tone.alpha(if dark { 0.22 } else { 0.14 }))
                .border(1.0, tone.alpha(0.45))
                .hover(tone.alpha(0.32))
                .press(t.press)
                .on_press(State::open_uploaded_documents)
                .child(
                    text("Ansehen")
                        .font(TextStyle::new(12.0, 600.0))
                        .color(tone),
                ),
        );
    }

    let close_size = if is_desktop { 30.0 } else { 34.0 };
    actions = actions.child(
        row()
            .key("upload-confirm-close-btn")
            .role("button")
            .label("Bestätigung schließen")
            .focusable(true)
            .size(close_size, close_size)
            .center()
            .radius(8.0)
            .hover(t.hover)
            .press(t.press)
            .on_press(State::dismiss_upload_confirmation)
            .child(icons::close(15.0, t.text_secondary)),
    );

    row()
        .key("upload-confirmation-toast")
        .role("status")
        .label(conf.title.clone())
        .absolute(x, y)
        .w(width)
        .px(14.0)
        .py(12.0)
        .center_y()
        .gap(12.0)
        .radius(14.0)
        .fill(card_bg)
        .border(1.5, tone.alpha(if dark { 0.72 } else { 0.65 }))
        .shadow(
            10.0,
            24.0,
            Color::srgba_u8(0, 0, 0, if dark { 140 } else { 42 }),
        )
        .child(badge)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(conf.title.clone())
                        .font(type_::TITLE)
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    text(conf.detail.clone())
                        .font(type_::BODY)
                        .color(t.text_secondary)
                        .wrap(),
                ),
        )
        .child(actions)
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

    let win_size = cx.window_size();
    let safe_area = cx.safe_area();
    let is_desktop = !cfg!(target_os = "android") && win_size.0 >= DESKTOP_BREAKPOINT;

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

    root = if is_desktop {
        root.child(desktop_layout(s, t, dark, accent, &k))
    } else {
        root.child(mobile_layout(
            s,
            t,
            dark,
            accent,
            &k,
            safe_area,
            cx.keyboard_inset(),
        ))
    };

    if let Some(conf) = &s.upload_confirmation {
        root = root.child(upload_confirmation_toast(
            conf, t, dark, win_size, safe_area, is_desktop,
        ));
    }

    if let Some(lb) = &s.lightbox {
        root = root.child(image_lightbox_overlay(
            lb, t, accent, win_size, safe_area, is_desktop,
        ));
    }
    root
}
