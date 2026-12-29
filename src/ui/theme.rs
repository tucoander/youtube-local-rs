//! Visual identity inspired by YouTube's dark theme, plus small painting helpers
//! shared by the custom cards, buttons and the player controls.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, TextStyle, Ui,
};

pub const BG: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x0f);
pub const SURFACE: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
pub const SURFACE_2: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const SURFACE_3: Color32 = Color32::from_rgb(0x3f, 0x3f, 0x3f);
pub const SURFACE_4: Color32 = Color32::from_rgb(0x52, 0x52, 0x52);
pub const BORDER: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
pub const TEXT: Color32 = Color32::from_rgb(0xf1, 0xf1, 0xf1);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xaa, 0xaa, 0xaa);
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x00, 0x00);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xd9, 0x00, 0x00);
pub const OK_GREEN: Color32 = Color32::from_rgb(0x2b, 0xa6, 0x40);
pub const INFO_BLUE: Color32 = Color32::from_rgb(0x3e, 0xa6, 0xff);
pub const ERROR_RED: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);
pub const DANGER_BG_HOVER: Color32 = Color32::from_rgb(0x5a, 0x1c, 0x1c);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.extreme_bg_color = SURFACE_2;
    visuals.faint_bg_color = SURFACE;
    visuals.code_bg_color = SURFACE_2;

    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = SURFACE_2;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_2;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(18);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = SURFACE_3;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_3;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(18);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = SURFACE_4;
    visuals.widgets.active.weak_bg_fill = SURFACE_4;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(18);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = SURFACE_3;
    visuals.widgets.open.weak_bg_fill = SURFACE_3;
    visuals.widgets.open.bg_stroke = Stroke::NONE;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.corner_radius = CornerRadius::same(18);
    visuals.widgets.open.expansion = 0.0;

    visuals.selection.bg_fill = Color32::from_rgb(0x7a, 0x1f, 0x1f);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 7.0);
    style.spacing.interact_size = vec2(40.0, 34.0);
    style.spacing.scroll.bar_width = 10.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style(style);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Accent,
    Secondary,
    Danger,
    Ghost,
}

fn button_colors(kind: ButtonKind) -> (Color32, Color32, Color32) {
    match kind {
        ButtonKind::Accent => (ACCENT, ACCENT_HOVER, Color32::WHITE),
        ButtonKind::Secondary => (SURFACE_2, SURFACE_3, TEXT),
        ButtonKind::Danger => (
            SURFACE_2,
            DANGER_BG_HOVER,
            Color32::from_rgb(0xff, 0x9a, 0x90),
        ),
        ButtonKind::Ghost => (Color32::TRANSPARENT, SURFACE_2, TEXT_MUTED),
    }
}

/// A compact pill button usable inside an existing layout.
pub fn pill(ui: &mut Ui, label: &str, kind: ButtonKind) -> Response {
    let (_, _, fg) = button_colors(kind);
    ui.scope(|ui| {
        let (base, hover, _) = button_colors(kind);
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = base;
        v.widgets.hovered.weak_bg_fill = hover;
        v.widgets.active.weak_bg_fill = hover;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, fg);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, fg);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, fg);
        let button = egui::Button::new(RichText::new(label).color(fg).size(13.5))
            .corner_radius(CornerRadius::same(18))
            .min_size(vec2(0.0, 34.0));
        ui.add(button)
    })
    .inner
}

/// Paints a pill button at an exact rectangle (used by the custom cards).
pub fn button_at(
    ui: &mut Ui,
    rect: Rect,
    id_source: impl std::hash::Hash,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let (base, hover, fg) = button_colors(kind);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.id().with(("paint-btn", id_source)), sense);
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    let painter = ui.painter();
    let (fill, text_color) = if !enabled {
        (SURFACE, TEXT_MUTED.gamma_multiply(0.6))
    } else if response.is_pointer_button_down_on() {
        (hover, fg)
    } else if response.hovered() {
        (hover, fg)
    } else {
        (base, fg)
    };
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(18), fill);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.0, FontFamily::Proportional),
        text_color,
    );
    response
}

/// Paints a circular icon button (play/pause, mute) centered at `rect`.
pub fn circle_icon_button(
    ui: &mut Ui,
    rect: Rect,
    id_source: impl std::hash::Hash,
    icon: CircleIcon,
    fill: Color32,
    fill_hover: Color32,
) -> Response {
    let response = ui
        .interact(rect, ui.id().with(("icon-btn", id_source)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let color = if response.hovered() || response.is_pointer_button_down_on() {
        fill_hover
    } else {
        fill
    };
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5;
    painter.circle_filled(center, radius, color);
    let icon_color = Color32::WHITE;
    match icon {
        CircleIcon::Play => paint_play(
            painter,
            center + vec2(radius * 0.08, 0.0),
            radius * 0.85,
            icon_color,
        ),
        CircleIcon::Pause => paint_pause(painter, center, radius * 0.8, icon_color),
        CircleIcon::Replay => paint_replay(painter, center, radius * 0.9, icon_color),
    }
    response
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircleIcon {
    Play,
    Pause,
    Replay,
}

pub fn paint_play(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.5;
    let points = vec![
        center + vec2(-h * 0.72, -h),
        center + vec2(-h * 0.72, h),
        center + vec2(h * 0.95, 0.0),
    ];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub fn paint_pause(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.5;
    let bar_w = (size * 0.26).max(3.0);
    let gap = size * 0.2;
    let left = Rect::from_center_size(
        center + vec2(-(gap * 0.5 + bar_w * 0.5), 0.0),
        vec2(bar_w, h * 2.0),
    );
    let right = Rect::from_center_size(
        center + vec2(gap * 0.5 + bar_w * 0.5, 0.0),
        vec2(bar_w, h * 2.0),
    );
    painter.rect_filled(left, CornerRadius::same(2), color);
    painter.rect_filled(right, CornerRadius::same(2), color);
}

pub fn paint_replay(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    // A circular arrow drawn as an arc with a small arrow head.
    let radius = size * 0.36;
    let n = 28;
    let start = -std::f32::consts::FRAC_PI_2 + 0.6;
    let sweep = std::f32::consts::TAU - 1.0;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = start + sweep * (i as f32 / n as f32);
        pts.push(pos2(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    painter.add(Shape::line(pts, Stroke::new((size * 0.11).max(2.0), color)));
    let tip = pos2(
        center.x + radius * start.cos(),
        center.y + radius * start.sin(),
    );
    let head = size * 0.2;
    let points = vec![
        tip + vec2(-head * 1.25, -head * 0.35),
        tip + vec2(head * 0.55, -head * 1.25),
        tip + vec2(head * 0.55, head * 0.55),
    ];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub fn paint_speaker(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    color: Color32,
    muted: bool,
) {
    let s = size * 0.5;
    // Speaker body: small rectangle + cone.
    let body = Rect::from_center_size(center + vec2(-s * 0.45, 0.0), vec2(s * 0.5, s * 0.55));
    painter.rect_filled(body, CornerRadius::same(1), color);
    let cone = vec![
        center + vec2(-s * 0.3, -s * 0.28),
        center + vec2(s * 0.12, -s * 0.72),
        center + vec2(s * 0.12, s * 0.72),
        center + vec2(-s * 0.3, s * 0.28),
    ];
    painter.add(Shape::convex_polygon(cone, color, Stroke::NONE));
    let stroke = Stroke::new((size * 0.09).max(1.6), color);
    if muted {
        let p1 = center + vec2(s * 0.35, -s * 0.3);
        let p2 = center + vec2(s * 0.85, s * 0.3);
        let p3 = center + vec2(s * 0.35, s * 0.3);
        let p4 = center + vec2(s * 0.85, -s * 0.3);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p3, p4], stroke);
    } else {
        for (i, r) in [0.42_f32, 0.78].into_iter().enumerate() {
            let radius = s * r;
            let a0 = -0.85_f32 + i as f32 * 0.05;
            let a1 = 0.85_f32 - i as f32 * 0.05;
            let mut pts = Vec::new();
            for k in 0..=10 {
                let a = a0 + (a1 - a0) * (k as f32 / 10.0);
                pts.push(pos2(
                    center.x + s * 0.25 + radius * a.cos(),
                    center.y + radius * a.sin(),
                ));
            }
            painter.add(Shape::line(pts, stroke));
        }
    }
}

/// YouTube-style brand mark: red rounded rectangle with a white play triangle.
pub fn paint_brand_mark(painter: &egui::Painter, center: Pos2, width: f32) {
    let rect = Rect::from_center_size(center, vec2(width, width * 0.7));
    painter.rect_filled(rect, CornerRadius::same((width * 0.2) as u8), ACCENT);
    paint_play(
        painter,
        center + vec2(width * 0.03, 0.0),
        width * 0.42,
        Color32::WHITE,
    );
}

/// Paints a small animated spinner using dots (no layout allocation required).
pub fn paint_spinner(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    time: f64,
    color: Color32,
) {
    let dots = 10;
    let phase = (time * 1.4).rem_euclid(1.0) as f32;
    for i in 0..dots {
        let t = i as f32 / dots as f32;
        let angle = t * std::f32::consts::TAU + phase * std::f32::consts::TAU;
        let pos = center + vec2(angle.cos() * radius, angle.sin() * radius);
        let alpha = 0.12 + 0.88 * t;
        painter.circle_filled(pos, (radius * 0.18).max(1.6), color.gamma_multiply(alpha));
    }
}

/// Rounded progress bar. `None` fraction paints an indeterminate animation.
pub fn paint_progress(painter: &egui::Painter, rect: Rect, fraction: Option<f32>, time: f64) {
    let radius = CornerRadius::same((rect.height() * 0.5) as u8);
    painter.rect_filled(rect, radius, SURFACE_3);
    match fraction {
        Some(f) => {
            let frac = f.clamp(0.0, 1.0);
            if frac > 0.0 {
                let width = if frac < 0.01 {
                    rect.height()
                } else {
                    rect.width() * frac
                };
                let fill = Rect::from_min_size(rect.min, vec2(width, rect.height()));
                painter.rect_filled(fill, radius, ACCENT);
            }
        }
        None => {
            let seg_w = rect.width() * 0.28;
            let travel = rect.width() + seg_w;
            let t = (time * 0.9).rem_euclid(1.0) as f32;
            let x0 = rect.left() - seg_w + travel * t;
            let seg = Rect::from_min_max(
                pos2(x0.max(rect.left()), rect.top()),
                pos2((x0 + seg_w).min(rect.right()), rect.bottom()),
            );
            if seg.width() > 1.0 {
                painter.rect_filled(seg, radius, ACCENT);
            }
        }
    }
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(19.0).strong().color(TEXT));
}

/// A subtle caption used for section subtitles.
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.5).color(TEXT_MUTED)
}

/// Word-wraps text into lines of at most `max_chars` characters.
pub fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(4);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    for word in text.split_whitespace() {
        let mut chunks: Vec<String> = Vec::new();
        let mut buf = String::new();
        let mut buf_len = 0usize;
        for ch in word.chars() {
            if buf_len == max_chars {
                chunks.push(std::mem::take(&mut buf));
                buf_len = 0;
            }
            buf.push(ch);
            buf_len += 1;
        }
        if !buf.is_empty() {
            chunks.push(buf);
        }
        for (i, chunk) in chunks.iter().enumerate() {
            let chunk_len = chunk.chars().count();
            let continues_word = i == 0;
            if current_len == 0 {
                current.push_str(chunk);
                current_len = chunk_len;
            } else if continues_word && current_len + 1 + chunk_len <= max_chars {
                current.push(' ');
                current.push_str(chunk);
                current_len += 1 + chunk_len;
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(chunk);
                current_len = chunk_len;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Wraps text and adds an ellipsis when it does not fit in `max_lines`.
pub fn wrap_truncate(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let max_chars = max_chars.max(4);
    let mut lines = wrap_text(text.trim(), max_chars);
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            let mut chars: Vec<char> = last.chars().collect();
            if chars.len() >= max_chars {
                chars.truncate(max_chars.saturating_sub(1));
            }
            chars.push('…');
            *last = chars.into_iter().collect();
        }
    }
    lines
}

/// Removes emoji, variation selectors and control characters that the bundled
/// UI fonts cannot render (shown as tofu boxes), collapsing whitespace.
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        let code = ch as u32;
        let dropped = ch.is_control()
            || matches!(code, 0xFE0E | 0xFE0F | 0x200D | 0x20E3 | 0x200B)
            || (0x1F000..=0x1FAFF).contains(&code)
            || (0x2600..=0x27BF).contains(&code)
            || (0x2B00..=0x2BFF).contains(&code);
        if dropped || ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
    }
    out
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_emoji_from_titles() {
        assert_eq!(
            clean_text("lofi hip hop radio \u{1F3A7} beats \u{2728} to relax"),
            "lofi hip hop radio beats to relax"
        );
        assert_eq!(
            clean_text("  N i g h t \u{1F319}  D r i v e  "),
            "N i g h t D r i v e"
        );
        assert_eq!(
            clean_text("Sem alterações: ação, coração e nº 1"),
            "Sem alterações: ação, coração e nº 1"
        );
    }

    #[test]
    fn wraps_and_truncates_titles() {
        let lines = wrap_text("Um título bem comprido para testar", 12);
        assert!(lines.iter().all(|l| l.chars().count() <= 12));
        assert_eq!(lines.join(" "), "Um título bem comprido para testar");

        let short = wrap_truncate("curto", 20, 2);
        assert_eq!(short, vec!["curto".to_string()]);

        let long = wrap_truncate(
            "Um título absurdamente comprido que jamais caberia em duas linhas de cartão",
            14,
            2,
        );
        assert_eq!(long.len(), 2);
        assert!(long[1].ends_with('…'));
        assert!(long.iter().all(|l| l.chars().count() <= 14));

        let huge_word = wrap_truncate("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 10, 2);
        assert_eq!(huge_word.len(), 2);
        assert!(huge_word[1].ends_with('…'));
    }
}
