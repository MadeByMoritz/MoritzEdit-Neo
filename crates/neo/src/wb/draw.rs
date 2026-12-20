// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Drawing helpers shared by all parts of the workbench.

use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::{Align, Fill, Painter};
use orbit_kit::text::FontSpec;
use orbit_kit::theme::Rgba;

use crate::colors::Colors;
use crate::icons;

/// Fonts and sizes of the workbench.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub ui: FontSpec,
    pub ui_small: FontSpec,
    pub ui_bold: FontSpec,
    pub ui_italic: FontSpec,
    pub heading: FontSpec,
    pub title: FontSpec,
    pub code: FontSpec,
    pub code_bold: FontSpec,
    pub code_small: FontSpec,
    /// Height of an editor line.
    pub line_h: f32,
    /// Advance of one monospace cell.
    pub char_w: f32,
    pub row_h: f32,
    pub tab_h: f32,
    pub status_h: f32,
    pub activity_w: f32,
    pub header_h: f32,
}

impl Metrics {
    pub fn new(code_size: f32, line_height: f32, weight: u16) -> Self {
        let code = FontSpec::code(code_size, weight);
        let line_h = if line_height >= 8.0 {
            line_height
        } else if line_height > 0.0 {
            (code_size * line_height).round()
        } else {
            (code_size * 1.4).round()
        };
        Self {
            ui: FontSpec::ui(13.0),
            ui_small: FontSpec::ui(11.0),
            ui_bold: FontSpec::ui_semibold(13.0),
            ui_italic: FontSpec::ui_italic(13.0),
            heading: FontSpec::display(28.0, false),
            title: FontSpec::display(18.0, false),
            code,
            code_bold: FontSpec::code(code_size, 700),
            code_small: FontSpec::code((code_size - 2.0).max(8.0), 400),
            line_h,
            char_w: code_size * 0.6,
            row_h: 22.0,
            tab_h: 35.0,
            status_h: 22.0,
            activity_w: 48.0,
            header_h: 35.0,
        }
    }
}

/// Text vertically centred on a line of height `h` starting at `y`.
pub fn line_text(
    p: &mut Painter<'_>,
    x: f32,
    y: f32,
    h: f32,
    clip: Rect,
    text: &str,
    font: FontSpec,
    color: Rgba,
) {
    let top = y + ((h - font.line_height()) / 2.0).floor();
    p.text_at(x, top, clip, text, font, color);
}

/// Label in a box, ellipsized.
pub fn label(p: &mut Painter<'_>, r: Rect, text: &str, font: FontSpec, color: Rgba) {
    p.text(r, text, font, color, Align::Start);
}

pub fn label_center(p: &mut Painter<'_>, r: Rect, text: &str, font: FontSpec, color: Rgba) {
    p.text(r, text, font, color, Align::Center);
}

pub fn label_end(p: &mut Painter<'_>, r: Rect, text: &str, font: FontSpec, color: Rgba) {
    p.text(r, text, font, color, Align::End);
}

pub fn icon(p: &mut Painter<'_>, r: Rect, name: &str, color: Rgba) {
    icons::draw(p, r, name, color);
}

/// A 16 px icon centred in `r`.
pub fn icon16(p: &mut Painter<'_>, r: Rect, name: &str, color: Rgba) {
    let c = r.center();
    icons::draw(p, Rect::new(c.x - 8.0, c.y - 8.0, 16.0, 16.0), name, color);
}

pub fn rect(p: &mut Painter<'_>, r: Rect, color: Rgba) {
    if color.a > 0 {
        p.fill_rect(r, color);
    }
}

pub fn round(p: &mut Painter<'_>, r: Rect, radius: f32, color: Rgba) {
    if color.a > 0 {
        p.round_rect(r, radius, Fill::Solid(color));
    }
}

pub fn outline(p: &mut Painter<'_>, r: Rect, radius: f32, color: Rgba) {
    p.outline(r, radius, color);
}

pub fn hline(p: &mut Painter<'_>, x: f32, y: f32, w: f32, color: Rgba) {
    p.fill_rect(Rect::new(x, y, w, 1.0), color);
}

pub fn vline(p: &mut Painter<'_>, x: f32, y: f32, h: f32, color: Rgba) {
    p.fill_rect(Rect::new(x, y, 1.0, h), color);
}

/// A drop shadow and a panel for floating widgets.
pub fn floating(p: &mut Painter<'_>, r: Rect, c: &Colors) {
    p.shadow(r, 8.0);
    round(p, r, 8.0, c.widget_bg);
    outline(p, r, 8.0, c.border);
}

/// A wavy underline for diagnostics.
pub fn squiggle(p: &mut Painter<'_>, x0: f32, x1: f32, y: f32, color: Rgba) {
    let mut x = x0;
    let mut up = true;
    while x < x1 {
        let w = (x1 - x).min(2.0);
        let yy = if up { y } else { y + 1.0 };
        p.fill_rect(Rect::new(x, yy, w, 1.0), color);
        x += 2.0;
        up = !up;
    }
}

/// Badge with a number (activity bar, tabs).
pub fn badge(p: &mut Painter<'_>, center: Point, n: usize, c: &Colors) {
    let text = if n > 99 {
        "99+".to_owned()
    } else {
        n.to_string()
    };
    let font = FontSpec::ui(9.0);
    let w = (p.measure(&text, font) + 8.0).max(16.0);
    let r = Rect::new(center.x - w / 2.0, center.y - 8.0, w, 16.0);
    round(p, r, 8.0, c.badge_bg);
    label_center(p, r, &text, font, c.badge_fg);
}

/// A small icon button; returns its rectangle.
pub fn tool(p: &mut Painter<'_>, r: Rect, name: &str, hovered: bool, active: bool, c: &Colors) {
    if hovered || active {
        let bg = if active {
            c.input_option_active
        } else {
            c.list_hover
        };
        round(p, r.inflate(-1.0), 4.0, bg);
    }
    let fg = if hovered || active {
        c.foreground
    } else {
        c.foreground_dim
    };
    icon16(p, r, name, fg);
}

/// A push button in the workbench style.
pub fn button(
    p: &mut Painter<'_>,
    r: Rect,
    text: &str,
    primary: bool,
    hovered: bool,
    c: &Colors,
    font: FontSpec,
) {
    let bg = if primary {
        if hovered {
            c.button_hover
        } else {
            c.button_bg
        }
    } else if hovered {
        c.list_hover
    } else {
        c.button_secondary
    };
    round(p, r, 3.0, bg);
    let fg = if primary { c.button_fg } else { c.foreground };
    label_center(p, r, text, font, fg);
}

/// A text input box with its content; the caret is at byte `caret`.
#[allow(clippy::too_many_arguments)]
pub fn input(
    p: &mut Painter<'_>,
    r: Rect,
    text: &str,
    placeholder: &str,
    caret: Option<usize>,
    sel: Option<(usize, usize)>,
    focused: bool,
    c: &Colors,
    font: FontSpec,
) {
    sunken_field(p, r, c);
    if focused {
        outline(p, r.inflate(1.0), 5.0, c.focus_border.with_alpha(0xC0));
    }
    let inner = Rect::new(r.x + 6.0, r.y, r.w - 12.0, r.h);
    // Scroll so the caret stays visible.
    let caret_x = caret
        .map(|i| p.measure(&text[..i.min(text.len())], font))
        .unwrap_or(0.0);
    let shift = (caret_x - inner.w + 4.0).max(0.0);
    p.push_clip(inner);
    if let Some((a, b)) = sel.filter(|(a, b)| a != b) {
        let (a, b) = (a.min(b), a.max(b));
        let xa = p.measure(&text[..a.min(text.len())], font);
        let xb = p.measure(&text[..b.min(text.len())], font);
        rect(
            p,
            Rect::new(inner.x + xa - shift, r.y + 3.0, xb - xa, r.h - 6.0),
            c.selection,
        );
    }
    if text.is_empty() {
        line_text(
            p,
            inner.x,
            r.y,
            r.h,
            inner,
            placeholder,
            font,
            c.foreground_faint,
        );
    } else {
        line_text(
            p,
            inner.x - shift,
            r.y,
            r.h,
            inner,
            text,
            font,
            c.foreground,
        );
    }
    if let (Some(_), true) = (caret, focused) {
        rect(
            p,
            Rect::new(inner.x + caret_x - shift, r.y + 4.0, 1.5, r.h - 8.0),
            c.cursor,
        );
    }
    p.pop_clip();
}

/// Mix towards transparent.
pub fn alpha(c: Rgba, a: u8) -> Rgba {
    c.with_alpha(a)
}

// --- Orbit look ----------------------------------------------------------
//
// The workbench is laid out like VS Code, but painted with the surfaces of
// Orbit Kit: graphite chrome with a gloss line, tabs with a pink underline
// that glows, glass selections with a pink rim and plastic buttons. The
// light theme keeps flat surfaces.

use orbit_kit::theme::{PlasticKind, VisualState};

fn orbit(c: &Colors) -> bool {
    c.kind != crate::colors::Kind::Light
}

/// A bar in Orbit's chrome: graphite gradient, gloss line on top.
pub fn chrome(p: &mut Painter<'_>, r: Rect, c: &Colors, flat: Rgba) {
    if orbit(c) && c.kind != crate::colors::Kind::HighContrast {
        p.panel_bar(r);
    } else {
        rect(p, r, flat);
    }
}

/// A softer chrome for section headers: the kit's chrome gradient.
pub fn header_bar(p: &mut Painter<'_>, r: Rect, c: &Colors) {
    if orbit(c) && c.kind != crate::colors::Kind::HighContrast {
        let stops = p.theme().chrome_stops();
        p.fill_gradient(r, &stops);
        hline(p, r.x, r.y, r.w, c.foreground.with_alpha(14));
    } else {
        rect(p, r, c.section_header_bg);
    }
}

/// A selected row: dark glass tinted pink with a pink rim.
pub fn glass(p: &mut Painter<'_>, r: Rect, focused: bool, window_active: bool, c: &Colors) {
    if orbit(c) {
        let look = p.theme().row_selection(focused, window_active);
        p.row_selection(r, 4.0, &look, false, false);
    } else {
        round(
            p,
            r,
            3.0,
            if focused {
                c.list_active
            } else {
                c.list_inactive
            },
        );
    }
}

/// A hovered row: a faint lift.
pub fn hover_row(p: &mut Painter<'_>, r: Rect, c: &Colors) {
    round(p, r, 4.0, c.list_hover);
}

/// A tab in Orbit's shape; the active one carries the pink underline with
/// its glow.
pub fn orbit_tab(
    p: &mut Painter<'_>,
    r: Rect,
    active: bool,
    hovered: bool,
    focused: bool,
    c: &Colors,
    face: Rgba,
) {
    if !orbit(c) {
        rect(p, r, face);
        if active {
            rect(p, Rect::new(r.x, r.bottom() - 2.0, r.w, 2.0), c.accent);
        }
        return;
    }
    if active {
        let top = face.mix(Rgba::rgb(255, 255, 255), 0.06);
        p.tab(r, 6.0, &[(0.0, top), (0.6, face)], true);
        underline_glow(
            p,
            r,
            if focused {
                c.accent
            } else {
                c.accent.with_alpha(0x90)
            },
        );
    } else {
        let t = if hovered {
            Rgba::rgb(0x34, 0x34, 0x3E)
        } else {
            Rgba::rgb(0x26, 0x26, 0x2E)
        };
        p.tab(
            r,
            6.0,
            &[(0.0, t), (1.0, Rgba::rgb(0x16, 0x16, 0x1B))],
            false,
        );
    }
}

/// Pink line at the bottom of `r` with a glow rising from it.
pub fn underline_glow(p: &mut Painter<'_>, r: Rect, color: Rgba) {
    let g = Rect::new(r.x + 3.0, r.y + r.h * 0.45, r.w - 6.0, r.h * 0.55 - 2.0);
    p.fill_gradient(
        g,
        &[(0.0, color.with_alpha(0)), (1.0, color.with_alpha(0x38))],
    );
    rect(
        p,
        Rect::new(r.x + 3.0, r.bottom() - 2.0, r.w - 6.0, 2.0),
        color,
    );
}

/// A plastic push button of the kit; `primary` is the pink default one.
pub fn plastic_button(
    p: &mut Painter<'_>,
    r: Rect,
    text: &str,
    primary: bool,
    hovered: bool,
    c: &Colors,
    font: FontSpec,
) {
    if !orbit(c) {
        button(p, r, text, primary, hovered, c, font);
        return;
    }
    let kind = if primary {
        PlasticKind::Accent
    } else {
        PlasticKind::Button
    };
    let state = VisualState {
        hover: if hovered { 1.0 } else { 0.0 },
        ..VisualState::default()
    };
    let look = p.theme().plastic(kind, state);
    p.plastic(r, 5.0, &look);
    p.text_shadowed(r, text, font, look.text, look.text_shadow, Align::Center);
}

/// A field set into the surface, as the kit draws text fields.
pub fn sunken_field(p: &mut Painter<'_>, r: Rect, c: &Colors) {
    if orbit(c) {
        p.sunken(r, 4.0, c.input_bg);
    } else {
        round(p, r, 3.0, c.input_bg);
        outline(p, r, 3.0, c.input_border);
    }
}

/// A scrollbar thumb of the kit.
pub fn thumb(p: &mut Painter<'_>, r: Rect, hovered: bool, c: &Colors) {
    if orbit(c) && r.w >= 6.0 && r.h >= 6.0 {
        let state = VisualState {
            hover: if hovered { 1.0 } else { 0.0 },
            ..VisualState::default()
        };
        let look = p.theme().plastic(PlasticKind::Thumb, state);
        p.plastic(r.inflate(-2.0), 3.0, &look);
    } else {
        rect(
            p,
            r,
            if hovered {
                c.scrollbar_hover
            } else {
                c.scrollbar
            },
        );
    }
}
