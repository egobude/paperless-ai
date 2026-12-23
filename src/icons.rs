//! Unified 24×24 vector SVG icon library (Lucide-inspired, round-capped strokes)
//! plus the matching Paperless-AI brand mark for titlebar, sidebar, and empty states.

use rune::{Color, El, LineCap, Shape, canvas};

fn stroke_icon(paths: &[&str], size: f32, color: Color) -> El {
    let stroke_w = if size <= 15.0 { 2.0 } else { 1.85 };
    let mut shape = Shape::new().view_box(24.0, 24.0);
    for d in paths {
        shape = shape.stroke_svg(d, stroke_w, LineCap::Round, color);
    }
    canvas(shape).size(size, size).a11y_hidden()
}

/// Paperless-AI brand emblem matching `assets/paperless-ai.png`.
pub fn brand_logo(size: f32, accent: Color) -> El {
    let dark_badge = Color::srgba_u8(6, 78, 59, 255);
    let white = Color::srgba_u8(255, 255, 255, 255);
    let mint = Color::srgba_u8(167, 243, 208, 255);
    let sparkle = Color::srgba_u8(254, 245, 175, 255);

    let shape = Shape::new()
        .view_box(24.0, 24.0)
        // Rounded squircle backdrop
        .fill_svg(
            "M5 1.5 H19 A3.5 3.5 0 0 1 22.5 5 V19 A3.5 3.5 0 0 1 19 22.5 H5 A3.5 3.5 0 0 1 1.5 19 V5 A3.5 3.5 0 0 1 5 1.5 Z",
            accent,
        )
        // Crisp white document sheet
        .fill_svg(
            "M6.5 5 H13.5 L17.5 9 V17.5 A1.5 1.5 0 0 1 16 19 H6.5 A1.5 1.5 0 0 1 5 17.5 V6.5 A1.5 1.5 0 0 1 6.5 5 Z",
            white,
        )
        // Folded corner
        .fill_svg("M13.5 5 V8.5 A0.5 0.5 0 0 0 14 9 H17.5 Z", mint)
        // Document text lines
        .stroke_svg("M7.5 11.5 H13", 1.5, LineCap::Round, accent)
        .stroke_svg("M7.5 14.5 H13.5", 1.3, LineCap::Round, Color::srgba_u8(148, 163, 184, 220))
        // AI sparkle medallion
        .fill_svg(
            "M17.2 13.5 A3.7 3.7 0 1 1 17.19 13.5 Z",
            dark_badge,
        )
        .fill_svg(
            "M17.2 14.8 Q17.4 17.0 19.6 17.2 Q17.4 17.4 17.2 19.6 Q17.0 17.4 14.8 17.2 Q17.0 17.0 17.2 14.8 Z",
            sparkle,
        );

    canvas(shape).size(size, size).a11y_hidden()
}

/// Cloud with upward upload arrow (Send tab & Drop zone).
pub fn upload_cloud(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 13 V21",
            "M8.5 16.5 L12 13 L15.5 16.5",
            "M19.5 17.5 A4 4 0 0 0 18.5 9.8 A5.5 5.5 0 0 0 7.8 8.3 A4.2 4.2 0 0 0 4.8 16.5",
        ],
        size,
        color,
    )
}

/// Paper-plane send icon.
pub fn send(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M21 3 L10 14",
            "M21 3 L14.5 21 L10 14 L3 9.5 Z",
        ],
        size,
        color,
    )
}

/// Stacked document archive icon (Documents tab).
pub fn documents(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M7 3 H15 L19 7 V18 A2 2 0 0 1 17 20 H7 A2 2 0 0 1 5 18 V5 A2 2 0 0 1 7 3 Z",
            "M14.5 3 V7.5 H19",
            "M9 11.5 H15",
            "M9 15 H13",
        ],
        size,
        color,
    )
}

/// Sliders / gear-like settings icon (Settings tab).
pub fn settings(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M4 7 H9",
            "M15 7 H20",
            "M12 4.5 A2.5 2.5 0 1 0 12 9.5 A2.5 2.5 0 1 0 12 4.5 Z",
            "M4 17 H11",
            "M17 17 H20",
            "M14 14.5 A2.5 2.5 0 1 0 14 19.5 A2.5 2.5 0 1 0 14 14.5 Z",
        ],
        size,
        color,
    )
}

/// Document with plus sign (Pick documents).
pub fn file_plus(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M6 3 H14 L18 7 V19 A2 2 0 0 1 16 21 H6 A2 2 0 0 1 4 19 V5 A2 2 0 0 1 6 3 Z",
            "M14 3 V7 H18",
            "M11 11.5 V17.5",
            "M8 14.5 H14",
        ],
        size,
        color,
    )
}

/// Photo / gallery frame icon.
pub fn image(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M5 4 H19 A2 2 0 0 1 21 6 V18 A2 2 0 0 1 19 20 H5 A2 2 0 0 1 3 18 V6 A2 2 0 0 1 5 4 Z",
            "M8.5 8.5 A1.3 1.3 0 1 0 8.5 11.1 A1.3 1.3 0 1 0 8.5 8.5 Z",
            "M20.5 15.5 L15.5 11 L7 19.5",
        ],
        size,
        color,
    )
}

/// Magnifying glass search icon.
pub fn search(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M11 4.5 A6.5 6.5 0 1 0 11 17.5 A6.5 6.5 0 1 0 11 4.5 Z",
            "M16 16 L20.5 20.5",
        ],
        size,
        color,
    )
}

/// Circular reload arrow icon.
pub fn refresh(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M20 12 A8 8 0 1 1 17.6 6.3",
            "M20 4.5 V8.5 H16",
        ],
        size,
        color,
    )
}

/// Eye / view document icon (Open file).
pub fn eye(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M2.5 12 C4.8 7.5 8.2 5.5 12 5.5 C15.8 5.5 19.2 7.5 21.5 12 C19.2 16.5 15.8 18.5 12 18.5 C8.2 18.5 4.8 16.5 2.5 12 Z",
            "M12 9.2 A2.8 2.8 0 1 0 12 14.8 A2.8 2.8 0 1 0 12 9.2 Z",
        ],
        size,
        color,
    )
}

/// Download arrow into tray icon (Save file).
pub fn download(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 4 V15",
            "M7.5 11 L12 15.5 L16.5 11",
            "M4 17.5 V19 A1.5 1.5 0 0 0 5.5 20.5 H18.5 A1.5 1.5 0 0 0 20 19 V17.5",
        ],
        size,
        color,
    )
}

/// External link / browser icon (Open in Web-UI).
pub fn external_link(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M14 4 H20 V10",
            "M10.5 13.5 L20 4",
            "M18 13.5 V18.5 A1.5 1.5 0 0 1 16.5 20 H5.5 A1.5 1.5 0 0 1 4 18.5 V7.5 A1.5 1.5 0 0 1 5.5 6 H10.5",
        ],
        size,
        color,
    )
}

/// Copy to clipboard icon.
pub fn copy(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M9 9 H18 A2 2 0 0 1 20 11 V19 A2 2 0 0 1 18 21 H9 A2 2 0 0 1 7 19 V11 A2 2 0 0 1 9 9 Z",
            "M5 15 H4.5 A1.5 1.5 0 0 1 3 13.5 V5 A2 2 0 0 1 5 3 H13.5 A1.5 1.5 0 0 1 15 4.5 V5",
        ],
        size,
        color,
    )
}

/// Sparkles / AI analysis icon.
pub fn sparkles(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 3 Q12.6 11.4 21 12 Q12.6 12.6 12 21 Q11.4 12.6 3 12 Q11.4 11.4 12 3 Z",
        ],
        size,
        color,
    )
}

/// Checkmark inside circle (Connected / Done).
pub fn check_circle(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 3 A9 9 0 1 0 12 21 A9 9 0 1 0 12 3 Z",
            "M8.5 12.2 L10.8 14.5 L15.8 9.5",
        ],
        size,
        color,
    )
}

/// Warning / alert icon (Setup needed / Error).
pub fn alert_circle(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 3 A9 9 0 1 0 12 21 A9 9 0 1 0 12 3 Z",
            "M12 8 V12.5",
            "M12 16 V16.2",
        ],
        size,
        color,
    )
}

/// Left arrow (Back navigation).
pub fn arrow_left(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M19 12 H5",
            "M11 6 L5 12 L11 18",
        ],
        size,
        color,
    )
}

/// Trash / clear finished icon.
pub fn trash(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M4 7 H20",
            "M9.5 4 H14.5",
            "M6.5 7 L7.5 19.5 A1.5 1.5 0 0 0 9 21 H15 A1.5 1.5 0 0 0 16.5 19.5 L17.5 7",
            "M10 11 V17",
            "M14 11 V17",
        ],
        size,
        color,
    )
}

/// User / correspondent icon.
pub fn user(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M12 5 A3.5 3.5 0 1 0 12 12 A3.5 3.5 0 1 0 12 5 Z",
            "M5 20 C5.5 16.2 8.2 14.5 12 14.5 C15.8 14.5 18.5 16.2 19 20",
        ],
        size,
        color,
    )
}

/// Calendar / date icon.
pub fn calendar(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M5 5 H19 A2 2 0 0 1 21 7 V19 A2 2 0 0 1 19 21 H5 A2 2 0 0 1 3 19 V7 A2 2 0 0 1 5 5 Z",
            "M8 3 V7",
            "M16 3 V7",
            "M3 10.5 H21",
        ],
        size,
        color,
    )
}

/// Tag / label icon.
pub fn tag(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M4 4 H11.5 L20 12.5 L12.5 20 L4 11.5 Z",
            "M8.2 8.2 A0.9 0.9 0 1 0 8.2 10 A0.9 0.9 0 1 0 8.2 8.2 Z",
        ],
        size,
        color,
    )
}

/// File text / document icon (for queue rows & metadata).
pub fn file_text(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M6 3 H14 L18 7 V19 A2 2 0 0 1 16 21 H6 A2 2 0 0 1 4 19 V5 A2 2 0 0 1 6 3 Z",
            "M14 3 V7 H18",
            "M8 12 H14",
            "M8 15.5 H13",
        ],
        size,
        color,
    )
}

/// Server / globe icon for settings & onboarding.
pub fn server(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M4 5 H20 A1.5 1.5 0 0 1 21.5 6.5 V9.5 A1.5 1.5 0 0 1 20 11 H4 A1.5 1.5 0 0 1 2.5 9.5 V6.5 A1.5 1.5 0 0 1 4 5 Z",
            "M4 13 H20 A1.5 1.5 0 0 1 21.5 14.5 V17.5 A1.5 1.5 0 0 1 20 19 H4 A1.5 1.5 0 0 1 2.5 17.5 V14.5 A1.5 1.5 0 0 1 4 13 Z",
            "M6.5 8 H6.7",
            "M6.5 16 H6.7",
        ],
        size,
        color,
    )
}

/// Pencil icon (Inline metadata editing).
pub fn edit(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M16.5 3.5 L20.5 7.5 L8.5 19.5 L4 20.5 L5 16 Z",
            "M14 6 L18 10",
        ],
        size,
        color,
    )
}

/// Crisp checkmark icon (Save changes).
pub fn check(size: f32, color: Color) -> El {
    stroke_icon(&["M5 12.5 L10 17.5 L19.5 7"], size, color)
}

/// Camera icon (Ephemeral multi-page document camera scan on Android).
pub fn camera(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M4 8 H7 L9 5 H15 L17 8 H20 A2 2 0 0 1 22 10 V18 A2 2 0 0 1 20 20 H4 A2 2 0 0 1 2 18 V10 A2 2 0 0 1 4 8 Z",
            "M12 10.5 A3.5 3.5 0 1 0 12 17.5 A3.5 3.5 0 1 0 12 10.5 Z",
        ],
        size,
        color,
    )
}

/// Chat bubble icon (AI RAG & document chat tab).
pub fn chat(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M5 5 H19 A2 2 0 0 1 21 7 V15 A2 2 0 0 1 19 17 H9 L4 21 V7 A2 2 0 0 1 5 5 Z",
            "M8.5 10 H15.5",
            "M8.5 13 H13",
        ],
        size,
        color,
    )
}

/// Magnifying glass with plus (Zoom in / enlarge image).
pub fn zoom_in(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M11 4.5 A6.5 6.5 0 1 0 11 17.5 A6.5 6.5 0 1 0 11 4.5 Z",
            "M16 16 L20.5 20.5",
            "M11 8.2 V13.8",
            "M8.2 11 H13.8",
        ],
        size,
        color,
    )
}

/// Magnifying glass with minus (Zoom out).
pub fn zoom_out(size: f32, color: Color) -> El {
    stroke_icon(
        &[
            "M11 4.5 A6.5 6.5 0 1 0 11 17.5 A6.5 6.5 0 1 0 11 4.5 Z",
            "M16 16 L20.5 20.5",
            "M8.2 11 H13.8",
        ],
        size,
        color,
    )
}

/// Crisp X close icon (Lightbox close).
pub fn close(size: f32, color: Color) -> El {
    stroke_icon(&["M6 6 L18 18", "M18 6 L6 18"], size, color)
}
