// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Drawing the text editor.

use orbit_i18n::tr;
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::text::FontSpec;
use orbit_kit::theme::Rgba;
use orbit_kit::widget::PaintCx;

use crate::colors::Colors;
use crate::text::{char_width, edit, Document};
use crate::wb::draw::{self, Metrics};
use crate::wb::editor::{EdOpts, Geometry, TextView};
use crate::wb::{Content, DocEntry, Focus, GitMark, Workbench};

/// Width of the minimap.
fn minimap_w(opts: &EdOpts, area: f32) -> f32 {
    if !opts.minimap {
        return 0.0;
    }
    (opts.minimap_cols as f32 * 1.0 + 10.0)
        .min(area * 0.18)
        .max(40.0)
}

/// Lay out the editor rectangle: gutter, text, minimap, scroll bars.
pub fn geometry(m: &Metrics, opts: &EdOpts, doc: &Document, rect: Rect, char_w: f32) -> Geometry {
    let lines = doc.len_lines().max(1);
    let digits = (lines as f32).log10().floor() as usize + 1;
    let glyph_w = if opts.glyph_margin { 18.0 } else { 0.0 };
    let numbers_w = if opts.line_numbers == "off" {
        6.0
    } else {
        digits.max(2) as f32 * char_w + 18.0
    };
    let fold_w = if opts.folding { 18.0 } else { 8.0 };
    let gutter_w = glyph_w + numbers_w + fold_w;
    let vscroll_w = 14.0;
    let mm_w = minimap_w(opts, rect.w);
    let (mm_x, text_x) = if opts.minimap_left {
        (rect.x, rect.x + mm_w + gutter_w)
    } else {
        (rect.right() - vscroll_w - mm_w, rect.x + gutter_w)
    };
    let text_w = (rect.w - gutter_w - mm_w - vscroll_w).max(10.0);
    let gutter_x = if opts.minimap_left {
        rect.x + mm_w
    } else {
        rect.x
    };
    let text = Rect::new(text_x, rect.y, text_w, rect.h);
    let cols = (text_w / char_w).floor().max(10.0) as usize;
    let wrap_cols = match opts.word_wrap.as_str() {
        "on" => cols,
        "wordWrapColumn" => opts.wrap_col,
        "bounded" => cols.min(opts.wrap_col),
        _ => 0,
    };
    Geometry {
        rect,
        gutter: Rect::new(gutter_x, rect.y, gutter_w, rect.h),
        glyph: Rect::new(gutter_x, rect.y, glyph_w, rect.h),
        numbers: Rect::new(gutter_x + glyph_w, rect.y, numbers_w, rect.h),
        fold: Rect::new(gutter_x + glyph_w + numbers_w, rect.y, fold_w, rect.h),
        text,
        minimap: Rect::new(mm_x, rect.y, mm_w, rect.h),
        vscroll: Rect::new(rect.right() - vscroll_w, rect.y, vscroll_w, rect.h),
        hscroll: Rect::new(text_x, rect.bottom() - 12.0, text_w, 12.0),
        find: Rect::new(0.0, 0.0, 0.0, 0.0),
        sticky_rows: 0,
        wrap_cols,
        line_h: m.line_h,
        char_w,
        max_width: 0.0,
    }
}

/// Nesting depth of brackets at the start of each line, for bracket pair
/// colours.
fn bracket_depths(doc: &Document, upto: usize) -> Vec<i32> {
    let mut out = Vec::with_capacity(upto + 1);
    let mut depth = 0i32;
    let limit = upto.min(60_000);
    for l in 0..=limit.min(doc.len_lines().saturating_sub(1)) {
        out.push(depth);
        for ch in doc.rope.line(l).chars() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = (depth - 1).max(0),
                _ => {}
            }
        }
    }
    out
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx, gi: usize, rect: Rect) {
    let Some(Content::Text(v)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let doc_id = v.doc;
    let Some(lang) = wb.docs.get(&doc_id).map(|d| d.doc.lang.clone()) else {
        return;
    };
    let opts = wb.opts(&lang);
    // One measured advance of the editor font.
    let char_w = {
        let w = p.measure("MMMMMMMMMM", wb.m.code) / 10.0;
        if w > 0.0 {
            w
        } else {
            wb.m.char_w
        }
    };
    wb.m.char_w = char_w;
    let c = wb.colors.clone();
    let m = wb.m;
    let focused = wb.focus == Focus::Editor
        && gi == wb.active_group
        && pcx.window_active
        && wb.quick.is_none();
    let caret_on = pcx.caret_visible || opts.cursor_style == "solid";
    let breakpoints: Vec<(usize, bool, String)> = wb
        .docs
        .get(&doc_id)
        .and_then(|d| d.doc.path.as_ref())
        .and_then(|p| wb.breakpoints.get(p).cloned())
        .unwrap_or_default();
    let debug_line = wb
        .debug
        .stopped_line_for(wb.docs.get(&doc_id).and_then(|d| d.doc.path.as_deref()));
    let Workbench { groups, docs, .. } = wb;
    let Some(Content::Text(view)) = groups[gi].active_tab_mut().map(|t| &mut t.content) else {
        return;
    };
    let Some(entry) = docs.get_mut(&doc_id) else {
        return;
    };
    let mut geo = geometry(&m, &opts, &entry.doc, rect, char_w);
    geo.find = view.geo.find;
    view.geo = geo;
    view.update_rows(&entry.doc, geo.wrap_cols);
    if view.reveal_center {
        view.reveal(&entry.doc, opts.cursor_surround);
    }
    view.clamp_scroll(opts.scroll_beyond);
    paint_view(
        p,
        &c,
        &m,
        &opts,
        view,
        entry,
        focused,
        caret_on,
        &breakpoints,
        debug_line,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_view(
    p: &mut Painter<'_>,
    c: &Colors,
    m: &Metrics,
    opts: &EdOpts,
    view: &mut TextView,
    entry: &mut DocEntry,
    focused: bool,
    caret_on: bool,
    breakpoints: &[(usize, bool, String)],
    debug_line: Option<usize>,
) {
    let geo = view.geo;
    let lh = geo.line_h;
    let cw = geo.char_w;
    draw::rect(p, geo.rect, c.editor_bg);
    let doc = &entry.doc;
    let rows_total = view.rows.len();
    let first_row = (view.scroll_y / lh).floor().max(0.0) as usize;
    let visible = (geo.text.h / lh).ceil() as usize + 1;
    let last_row = (first_row + visible).min(rows_total);
    let last_line = view.rows.row(last_row.saturating_sub(1), doc).line;
    if !entry.hl.ensure(doc, last_line + 1) {
        // Colouring continues on the next frame.
    }
    entry.doc.dirty_line = entry.hl.done();
    let doc = &entry.doc;
    let primary = view.primary_sel();
    let (pline, _) = doc.pos_to_lc(primary.head);
    let fold_ranges = if opts.folding {
        view.fold_ranges(doc).to_vec()
    } else {
        Vec::new()
    };
    let depths = if opts.bracket_colors {
        bracket_depths(doc, last_line + 1)
    } else {
        Vec::new()
    };
    let tab = doc.tab_size.max(1);

    // Occurrences of the word under the caret and of the selection.
    update_occurrences(view, doc, opts);
    // Find matches.
    let find_matches = if view.find.visible {
        view.find.matches.clone()
    } else {
        Vec::new()
    };
    let current_find = view.find.current;

    let text_clip = geo.text;
    let max_cols = std::cell::Cell::new(0usize);
    p.push_clip(geo.rect);
    for r in first_row..last_row {
        let row = view.rows.row(r, doc);
        let y = geo.text.y + r as f32 * lh - view.scroll_y;
        let line = row.line;
        let line_start = doc.line_start(line);
        let line_len = doc.line_len(line);
        let row_vstart = doc.visual_col(line, row.start);
        let x_of = |col: usize| -> f32 {
            geo.text.x + (doc.visual_col(line, col) - row_vstart) as f32 * cw - view.scroll_x
        };
        // Current line.
        let sel_empty = view.sels.iter().all(|s| s.is_empty());
        if line == pline
            && sel_empty
            && (opts.line_highlight == "line" || opts.line_highlight == "all")
        {
            draw::rect(p, Rect::new(geo.text.x, y, geo.text.w, lh), c.current_line);
        }
        if debug_line == Some(line) {
            draw::rect(p, Rect::new(geo.text.x, y, geo.text.w, lh), c.debug_line);
        }
        p.push_clip(text_clip);
        // Diff or git line backgrounds are left to the gutter.
        // Find matches.
        for (i, (a, b)) in find_matches.iter().enumerate() {
            let (a, b) = (*a, *b);
            let ls = line_start + row.start;
            let le = line_start + row.end;
            if b <= ls || a > le || (a == le && row.end < line_len) {
                continue;
            }
            let x0 = x_of((a.max(ls) - line_start).min(row.end));
            let x1 = x_of((b.min(le) - line_start).min(row.end));
            let col = if Some(i) == current_find {
                c.find_match
            } else {
                c.find_match_other
            };
            draw::rect(p, Rect::new(x0, y, (x1 - x0).max(2.0), lh), col);
            if Some(i) == current_find {
                draw::outline(p, Rect::new(x0, y, (x1 - x0).max(2.0), lh), 0.0, c.warning);
            }
        }
        // Occurrences.
        for (a, b) in &view.occurrences {
            let ls = line_start + row.start;
            let le = line_start + row.end;
            if *b <= ls || *a >= le {
                continue;
            }
            let x0 = x_of(a.max(&ls) - line_start);
            let x1 = x_of(b.min(&le) - line_start);
            draw::rect(p, Rect::new(x0, y, x1 - x0, lh), c.word_highlight);
        }
        // Selections.
        for s in &view.sels {
            if s.is_empty() {
                continue;
            }
            let (a, b) = (s.start(), s.end());
            let ls = line_start + row.start;
            let le = line_start + row.end;
            if b < ls || a > le + 1 || (a == le + 1 && a > ls) {
                continue;
            }
            if b == ls && a < ls && row.start == 0 {
                continue;
            }
            let x0 = x_of(a.max(ls) - line_start);
            let through_eol = b > le && row.end == line_len;
            let x1 = if through_eol {
                x_of(row.end) + cw * 0.6
            } else {
                x_of(b.min(le) - line_start)
            };
            let col = if focused {
                c.selection
            } else {
                c.selection_inactive
            };
            draw::rect(p, Rect::new(x0, y, (x1 - x0).max(0.0), lh), col);
        }
        // Bracket pair.
        if let Some((a, b)) = view.bracket_pair {
            for pos in [a, b] {
                let (bl, bc) = doc.pos_to_lc(pos);
                if bl == line && bc >= row.start && bc < row.end.max(row.start + 1) {
                    let x0 = x_of(bc);
                    let r = Rect::new(x0, y, cw, lh);
                    draw::rect(p, r, c.bracket_match);
                    draw::outline(p, r, 0.0, c.foreground_faint);
                }
            }
        }
        // Indent guides.
        let text = doc.line(line);
        if opts.guides && row.start == 0 {
            let lead = indent_width(&text, tab).unwrap_or_else(|| {
                // Blank lines take the indentation of the next non-blank line.
                ((line + 1)..doc.len_lines().min(line + 50))
                    .find_map(|l| indent_width(&doc.line(l), tab))
                    .unwrap_or(0)
            });
            let active_level = indent_width(&doc.line(pline), tab).unwrap_or(0);
            let mut lvl = 0;
            while lvl < lead {
                let gx = geo.text.x + lvl as f32 * cw - view.scroll_x;
                let active = lvl + tab == active_level && line >= pline.saturating_sub(200);
                draw::vline(
                    p,
                    gx.round(),
                    y,
                    lh,
                    if active {
                        c.indent_guide_active
                    } else {
                        c.indent_guide
                    },
                );
                lvl += tab;
            }
        }
        // Rulers.
        for rc in &opts.rulers {
            let rx = geo.text.x + *rc as f32 * cw - view.scroll_x;
            draw::vline(p, rx.round(), y, lh, c.ruler);
        }
        // Text.
        let spans = entry.hl.line(line).to_vec();
        let chars: Vec<char> = text.chars().collect();
        let mut vcol = row_vstart;
        let base_y = y + ((lh - m.code.line_height()) / 2.0).floor();
        let mut seg = String::new();
        let mut seg_start = 0usize;
        let mut seg_color = c.editor_fg;
        let mut seg_font = m.code;
        let mut depth = depths.get(line).copied().unwrap_or(0);
        // Walk brackets before the row so wrapped rows keep their depth.
        for ch in chars.iter().take(row.start) {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = (depth - 1).max(0),
                _ => {}
            }
        }
        let flush =
            |p: &mut Painter<'_>, seg: &mut String, start_v: usize, color: Rgba, font: FontSpec| {
                if !seg.is_empty() {
                    let x = geo.text.x + (start_v - row_vstart) as f32 * cw - view.scroll_x;
                    if x < geo.text.right()
                        && x + seg.chars().count() as f32 * cw * 2.0 > geo.text.x
                    {
                        p.text_at(x, base_y, text_clip, seg, font, color);
                    }
                    seg.clear();
                }
            };
        let mut span_i = 0;
        let ws_mode = opts.render_ws.as_str();
        let trailing_from = chars
            .iter()
            .rposition(|ch| !ch.is_whitespace())
            .map_or(0, |i| i + 1);
        let leading_to = chars
            .iter()
            .position(|ch| !ch.is_whitespace())
            .unwrap_or(chars.len());
        for (ci, ch) in chars.iter().enumerate().take(row.end).skip(row.start) {
            while span_i < spans.len() && spans[span_i].end <= ci {
                span_i += 1;
            }
            let (mut color, bold) = spans
                .get(span_i)
                .filter(|s| s.start <= ci)
                .map_or((c.editor_fg, false), |s| (s.color, s.bold));
            let is_bracket = matches!(ch, '(' | '[' | '{' | ')' | ']' | '}');
            if is_bracket && opts.bracket_colors && !depths.is_empty() {
                let d = if matches!(ch, ')' | ']' | '}') {
                    (depth - 1).max(0)
                } else {
                    depth
                };
                color = c.brackets[(d as usize) % 3];
            }
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = (depth - 1).max(0),
                _ => {}
            }
            let font = if bold { m.code_bold } else { m.code };
            let w = if *ch == '\t' {
                tab - vcol % tab
            } else {
                char_width(*ch)
            };
            // Whitespace markers.
            if *ch == ' ' || *ch == '\t' {
                let show = match ws_mode {
                    "all" => true,
                    "boundary" => {
                        ci < leading_to
                            || ci >= trailing_from
                            || chars.get(ci + 1) == Some(&' ')
                            || (ci > 0 && chars[ci - 1] == ' ')
                    }
                    "trailing" => ci >= trailing_from,
                    "selection" => view.sels.iter().any(|s| {
                        let pos = line_start + ci;
                        !s.is_empty() && pos >= s.start() && pos < s.end()
                    }),
                    _ => false,
                };
                flush(p, &mut seg, seg_start, seg_color, seg_font);
                if show {
                    let x = geo.text.x + (vcol - row_vstart) as f32 * cw - view.scroll_x;
                    if *ch == ' ' {
                        draw::rect(
                            p,
                            Rect::new(x + cw / 2.0 - 1.0, y + lh / 2.0 - 1.0, 2.0, 2.0),
                            c.whitespace,
                        );
                    } else {
                        let wpx = w as f32 * cw;
                        draw::hline(p, x + 2.0, y + lh / 2.0, wpx - 4.0, c.whitespace);
                        draw::rect(
                            p,
                            Rect::new(x + wpx - 4.0, y + lh / 2.0 - 2.0, 1.0, 5.0),
                            c.whitespace,
                        );
                    }
                }
                vcol += w;
                seg_start = vcol;
                continue;
            }
            if (ch.is_control() || *ch == '\u{feff}' || *ch == '\u{200b}') && opts.control_chars {
                flush(p, &mut seg, seg_start, seg_color, seg_font);
                let x = geo.text.x + (vcol - row_vstart) as f32 * cw - view.scroll_x;
                draw::rect(
                    p,
                    Rect::new(x, y + 2.0, cw * w as f32, lh - 4.0),
                    c.error.with_alpha(0x50),
                );
                vcol += w;
                seg_start = vcol;
                continue;
            }
            if seg.is_empty() {
                seg_start = vcol;
                seg_color = color;
                seg_font = font;
            } else if color != seg_color
                || font != seg_font
                || w > 1
                || seg.chars().last().is_some_and(|l| char_width(l) > 1)
            {
                flush(p, &mut seg, seg_start, seg_color, seg_font);
                seg_start = vcol;
                seg_color = color;
                seg_font = font;
            }
            seg.push(*ch);
            vcol += w;
        }
        flush(p, &mut seg, seg_start, seg_color, seg_font);
        max_cols.set(max_cols.get().max(vcol));
        // Folded region marker.
        if row.end == line_len && view.folds.iter().any(|(a, _)| *a == line) {
            let x = x_of(line_len) + cw;
            let r = Rect::new(x, y + 3.0, cw * 3.0, lh - 6.0);
            draw::round(p, r, 3.0, c.selection_inactive);
            draw::label_center(p, r, "⋯", m.code_small, c.foreground_dim);
        }
        // Inline values while debugging.
        for (iline, txt) in &view.inline_values {
            if *iline == line && row.end == line_len {
                let x = x_of(line_len) + cw * 2.0;
                p.text_at(x, base_y, text_clip, txt, m.code, c.foreground_faint);
            }
        }
        // Diagnostics.
        for d in &entry.diags {
            let (sl, sc) = d.start;
            let (el, ec) = d.end;
            if line < sl || line > el {
                continue;
            }
            let a = if line == sl { sc } else { 0 };
            let b = if line == el { ec } else { line_len };
            let (a, b) = (a.max(row.start), b.min(row.end));
            if b < a || (a == b && !(sl == el && sc == ec)) {
                if !(sl == el && sc == ec && a == b) {
                    continue;
                }
            }
            let x0 = x_of(a);
            let x1 = if b > a { x_of(b) } else { x0 + cw };
            let col = match d.severity {
                1 => c.error,
                2 => c.warning,
                3 => c.info,
                _ => c.hint,
            };
            if d.severity == 4 {
                draw::rect(
                    p,
                    Rect::new(x0, y + lh - 2.0, (x1 - x0).min(cw * 3.0), 1.0),
                    col,
                );
            } else {
                draw::squiggle(p, x0, x1.max(x0 + cw), y + lh - 3.0, col);
            }
        }
        // Ctrl-hover link underline.
        if let Some((a, b)) = view.ctrl_link {
            let (al, ac) = doc.pos_to_lc(a);
            if al == line {
                let (_, bc) = doc.pos_to_lc(b);
                let x0 = x_of(ac.max(row.start));
                let x1 = x_of(bc.min(row.end));
                draw::hline(p, x0, y + lh - 2.0, x1 - x0, c.link);
            }
        }
        // Carets.
        if caret_on && focused || !focused && opts.cursor_style.contains("block") {
            for s in &view.sels {
                let (cl, cc) = doc.pos_to_lc(s.head);
                if cl != line || cc < row.start || cc > row.end {
                    continue;
                }
                if cc == row.end && row.end < line_len && row.end > row.start {
                    continue;
                }
                let x = x_of(cc);
                let ch_w = chars
                    .get(cc)
                    .map_or(1, |ch| if *ch == '\t' { 1 } else { char_width(*ch) })
                    as f32
                    * cw;
                let col = if focused {
                    c.cursor
                } else {
                    c.foreground_faint
                };
                match opts.cursor_style.as_str() {
                    "block" => {
                        if focused {
                            draw::rect(p, Rect::new(x, y, ch_w, lh), col);
                            if let Some(ch) = chars.get(cc).filter(|ch| !ch.is_whitespace()) {
                                p.text_at(
                                    x,
                                    base_y,
                                    text_clip,
                                    &ch.to_string(),
                                    m.code,
                                    c.editor_bg,
                                );
                            }
                        } else {
                            draw::outline(p, Rect::new(x, y, ch_w, lh), 0.0, col);
                        }
                    }
                    "block-outline" => draw::outline(p, Rect::new(x, y, ch_w, lh), 0.0, col),
                    "underline" => draw::rect(p, Rect::new(x, y + lh - 2.0, ch_w, 2.0), col),
                    "underline-thin" => draw::rect(p, Rect::new(x, y + lh - 1.0, ch_w, 1.0), col),
                    "line-thin" => draw::rect(p, Rect::new(x, y, 1.0, lh), col),
                    _ => {
                        if focused {
                            draw::rect(p, Rect::new(x, y, opts.cursor_width, lh), col);
                        }
                    }
                }
            }
        }
        p.pop_clip();
        // Gutter.
        draw::rect(p, Rect::new(geo.gutter.x, y, geo.gutter.w, lh), c.editor_bg);
        if line == pline
            && sel_empty
            && (opts.line_highlight == "gutter" || opts.line_highlight == "all")
        {
            draw::rect(
                p,
                Rect::new(geo.gutter.x, y, geo.gutter.w, lh),
                c.current_line,
            );
        }
        if row.start == 0 {
            // Breakpoints and the debug position.
            if let Some((_, enabled, cond)) = breakpoints.iter().find(|(l, _, _)| *l == line) {
                let bc = if *enabled {
                    c.breakpoint
                } else {
                    c.foreground_faint
                };
                let cr = Rect::new(geo.glyph.x + 3.0, y + (lh - 12.0) / 2.0, 12.0, 12.0);
                draw::round(p, cr, 6.0, bc);
                if !cond.is_empty() {
                    draw::rect(p, Rect::new(cr.x + 3.0, cr.y + 4.0, 6.0, 1.5), c.editor_bg);
                    draw::rect(p, Rect::new(cr.x + 3.0, cr.y + 7.0, 6.0, 1.5), c.editor_bg);
                }
            } else if geo.glyph.w > 0.0
                && geo
                    .glyph
                    .contains(Point::new(view.hover_point.map_or(-1.0, |h| h.x), y + 1.0))
                && view.hover_point.is_some_and(|h| h.y >= y && h.y < y + lh)
            {
                draw::round(
                    p,
                    Rect::new(geo.glyph.x + 3.0, y + (lh - 12.0) / 2.0, 12.0, 12.0),
                    6.0,
                    c.breakpoint.with_alpha(0x60),
                );
            }
            if debug_line == Some(line) {
                draw::icon(
                    p,
                    Rect::new(geo.glyph.x + 1.0, y + (lh - 16.0) / 2.0, 16.0, 16.0),
                    "arrow-right",
                    c.warning,
                );
            }
            if opts.line_numbers != "off" {
                let n = if opts.line_numbers == "relative" && line != pline {
                    line.abs_diff(pline).to_string()
                } else if opts.line_numbers == "interval" && line != pline && (line + 1) % 10 != 0 {
                    String::new()
                } else {
                    (line + 1).to_string()
                };
                let col = if line == pline {
                    c.line_number_active
                } else {
                    c.line_number
                };
                let tw = n.chars().count() as f32 * cw;
                let nx = geo.numbers.right() - 10.0 - tw;
                p.text_at(
                    nx,
                    y + ((lh - m.code.line_height()) / 2.0).floor(),
                    geo.numbers,
                    &n,
                    m.code,
                    col,
                );
            }
            if opts.folding {
                let folded = view.folds.iter().any(|(a, _)| *a == line);
                let can = fold_ranges.get(line).copied().flatten().is_some();
                let show = opts.fold_controls == "always"
                    || folded
                    || geo
                        .gutter
                        .contains(view.hover_point.unwrap_or(Point::new(-1.0, -1.0)));
                if (can && show) || folded {
                    let fr = Rect::new(geo.fold.x + 1.0, y + (lh - 16.0) / 2.0, 16.0, 16.0);
                    draw::icon(
                        p,
                        fr,
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        c.foreground_dim,
                    );
                }
            }
        }
        // Git change bars between numbers and folding.
        for (a, b, mark) in &entry.git {
            if line < *a || line > *b {
                continue;
            }
            let gx = geo.fold.x - 2.0;
            match mark {
                GitMark::Added => draw::rect(p, Rect::new(gx, y, 3.0, lh), c.git_added),
                GitMark::Modified => draw::rect(p, Rect::new(gx, y, 3.0, lh), c.git_modified),
                GitMark::Deleted => {
                    draw::rect(p, Rect::new(gx, y + lh - 3.0, 6.0, 4.0), c.git_deleted);
                }
            }
        }
    }
    // Area below the last line.
    let end_y = geo.text.y + rows_total as f32 * lh - view.scroll_y;
    if end_y < geo.rect.bottom() {
        draw::rect(
            p,
            Rect::new(
                geo.gutter.x,
                end_y.max(geo.rect.y),
                geo.gutter.w,
                geo.rect.bottom() - end_y.max(geo.rect.y),
            ),
            c.editor_bg,
        );
    }
    view.geo.max_width = max_cols.get() as f32 * cw + cw * 4.0;
    // Gutter shadow when scrolled sideways.
    if view.scroll_x > 0.0 {
        draw::rect(
            p,
            Rect::new(geo.text.x, geo.rect.y, 4.0, geo.rect.h),
            c.scrollbar_shadow.with_alpha(0x50),
        );
    }
    paint_sticky(p, c, m, opts, view, doc, &fold_ranges, first_row);
    if view.scroll_y > 0.0 && view.geo.sticky_rows == 0 {
        draw::rect(
            p,
            Rect::new(geo.rect.x, geo.rect.y, geo.rect.w, 3.0),
            c.scrollbar_shadow.with_alpha(0x60),
        );
    }
    paint_minimap(p, c, opts, view, entry, first_row, visible);
    paint_scrollbars(p, c, view, entry, opts);
    if view.find.visible {
        paint_find(p, c, m, view);
    }
    p.pop_clip();
}

fn indent_width(text: &str, tab: usize) -> Option<usize> {
    if text.trim().is_empty() {
        return None;
    }
    let mut w = 0;
    for ch in text.chars() {
        match ch {
            ' ' => w += 1,
            '\t' => w += tab - w % tab,
            _ => break,
        }
    }
    Some(w)
}

fn update_occurrences(view: &mut TextView, doc: &Document, opts: &EdOpts) {
    let p = view.primary_sel();
    let key = (doc.version, p.head * 2 + usize::from(p.is_empty()));
    if view.occ_key == key {
        return;
    }
    view.occ_key = key;
    view.occurrences.clear();
    view.bracket_pair = if opts.match_brackets && p.is_empty() {
        edit::matching_bracket(doc, p.head).map(|(a, b)| (a.min(b), a.max(b)))
    } else {
        None
    };
    if view.sels.len() > 1 || doc.len_chars() > 2_000_000 {
        return;
    }
    let (needle, whole) = if p.is_empty() {
        if !opts.occurrences {
            return;
        }
        match edit::word_at(doc, p.head) {
            Some((a, b)) => (doc.slice(a, b), true),
            None => return,
        }
    } else {
        if !opts.selection_highlight || p.end() - p.start() > 200 {
            return;
        }
        let s = doc.slice(p.start(), p.end());
        if s.contains('\n') || s.trim().is_empty() {
            return;
        }
        (s, false)
    };
    let text = doc.text();
    let n = needle.chars().count();
    let mut char_pos = 0;
    let mut byte_pos = 0;
    for (i, _) in text.match_indices(&needle) {
        char_pos += text[byte_pos..i].chars().count();
        byte_pos = i;
        if whole {
            let before = char_pos.checked_sub(1).and_then(|q| doc.char_at(q));
            let after = doc.char_at(char_pos + n);
            if before.is_some_and(crate::text::is_word_char)
                || after.is_some_and(crate::text::is_word_char)
            {
                continue;
            }
        }
        if !p.is_empty() && char_pos == p.start() {
            continue;
        }
        view.occurrences.push((char_pos, char_pos + n));
        if view.occurrences.len() > 2000 {
            break;
        }
    }
    if whole && view.occurrences.len() <= 1 {
        view.occurrences.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_sticky(
    p: &mut Painter<'_>,
    c: &Colors,
    m: &Metrics,
    opts: &EdOpts,
    view: &mut TextView,
    doc: &Document,
    ranges: &[Option<usize>],
    first_row: usize,
) {
    view.geo.sticky_rows = 0;
    if !opts.sticky || view.scroll_y <= 0.0 || ranges.is_empty() {
        return;
    }
    let geo = view.geo;
    let lh = geo.line_h;
    let top_line = view.rows.row(first_row, doc).line;
    let mut headers: Vec<usize> = Vec::new();
    for l in (0..top_line).rev() {
        if let Some(Some(end)) = ranges.get(l) {
            if *end >= top_line + headers.len() && !view.rows.is_hidden(l) {
                headers.push(l);
                if headers.len() >= 5 {
                    break;
                }
            }
        }
        if top_line - l > 5000 {
            break;
        }
    }
    headers.reverse();
    if headers.is_empty() {
        return;
    }
    let n = headers.len();
    view.geo.sticky_rows = n;
    let area = Rect::new(
        geo.rect.x,
        geo.rect.y,
        geo.rect.w - geo.vscroll.w - geo.minimap.w,
        n as f32 * lh,
    );
    draw::rect(p, area, c.sticky_bg);
    for (i, l) in headers.iter().enumerate() {
        let y = geo.rect.y + i as f32 * lh;
        let base_y = y + ((lh - m.code.line_height()) / 2.0).floor();
        let n = (l + 1).to_string();
        let tw = n.chars().count() as f32 * geo.char_w;
        p.text_at(
            geo.numbers.right() - 10.0 - tw,
            base_y,
            geo.numbers,
            &n,
            m.code,
            c.line_number,
        );
        let text = doc.line(*l);
        let shown: String = text
            .chars()
            .map(|ch| if ch == '\t' { ' ' } else { ch })
            .collect();
        let mut x = geo.text.x - view.scroll_x;
        // Expand tabs for the shown text.
        let lead_tabs = text.chars().take_while(|ch| *ch == '\t').count();
        x += (lead_tabs * (doc.tab_size.max(1) - 1)) as f32 * geo.char_w;
        p.text_at(x, base_y, geo.text, &shown, m.code, c.editor_fg);
    }
    draw::hline(p, area.x, area.bottom(), area.w, c.scrollbar_shadow);
}

fn paint_minimap(
    p: &mut Painter<'_>,
    c: &Colors,
    opts: &EdOpts,
    view: &TextView,
    entry: &DocEntry,
    first_row: usize,
    visible: usize,
) {
    let mm = view.geo.minimap;
    if mm.w <= 0.0 {
        return;
    }
    let doc = &entry.doc;
    draw::rect(p, mm, c.editor_bg);
    let row_h = 2.0f32;
    let rows = view.rows.len();
    let cap = (mm.h / row_h) as usize;
    // First row shown in the minimap: proportional to the scroll.
    let mm_first = if rows <= cap {
        0
    } else {
        let max_first = rows - cap;
        let frac = first_row as f32 / (rows.saturating_sub(visible).max(1)) as f32;
        ((max_first as f32) * frac.min(1.0)) as usize
    };
    p.push_clip(mm);
    for i in 0..cap.min(rows.saturating_sub(mm_first)) {
        let r = mm_first + i;
        let row = view.rows.row(r, doc);
        let y = mm.y + i as f32 * row_h;
        let spans = entry.hl.line(row.line);
        let text: Vec<char> = doc.line(row.line).chars().collect();
        let mut x = mm.x + 4.0;
        let mut col = 0;
        for (ci, ch) in text.iter().enumerate().take(row.end).skip(row.start) {
            let w = if *ch == '\t' { doc.tab_size } else { 1 };
            if !ch.is_whitespace() {
                let color = spans
                    .iter()
                    .find(|s| s.start <= ci && ci < s.end)
                    .map_or(c.editor_fg, |s| s.color);
                if opts.minimap_chars {
                    draw::rect(p, Rect::new(x, y, 1.0, row_h - 0.5), color.with_alpha(0xB0));
                } else {
                    draw::rect(p, Rect::new(x, y, 1.0, row_h), color.with_alpha(0x70));
                }
            }
            x += w as f32;
            col += w;
            if col >= opts.minimap_cols || x >= mm.right() {
                break;
            }
        }
        // Selections and find matches.
        for s in &view.sels {
            let (a, _) = doc.pos_to_lc(s.start());
            let (b, _) = doc.pos_to_lc(s.end());
            if !s.is_empty() && row.line >= a && row.line <= b {
                draw::rect(
                    p,
                    Rect::new(mm.x, y, mm.w, row_h),
                    c.selection.with_alpha(0x80),
                );
            }
        }
        for (a, b, mark) in &entry.git {
            if row.line >= *a && row.line <= *b {
                let col = match mark {
                    GitMark::Added => c.git_added,
                    GitMark::Modified => c.git_modified,
                    GitMark::Deleted => c.git_deleted,
                };
                draw::rect(p, Rect::new(mm.x, y, 2.0, row_h), col);
            }
        }
    }
    // Slider over the visible part.
    let sy = mm.y + (first_row.saturating_sub(mm_first)) as f32 * row_h;
    let sh = (visible as f32 * row_h).min(mm.h);
    let hover = view.hover_point.is_some_and(|h| mm.contains(h));
    if hover || matches!(view.drag, crate::wb::editor::Drag::Minimap) {
        draw::rect(p, Rect::new(mm.x, sy, mm.w, sh), c.minimap_slider);
    }
    p.pop_clip();
    if view.scroll_x > 0.0 || true {
        draw::vline(p, mm.x, mm.y, mm.h, c.editor_bg);
    }
}

fn paint_scrollbars(
    p: &mut Painter<'_>,
    c: &Colors,
    view: &TextView,
    entry: &DocEntry,
    opts: &EdOpts,
) {
    let g = view.geo;
    let vs = g.vscroll;
    let doc = &entry.doc;
    draw::vline(p, vs.x, vs.y, vs.h, c.border.with_alpha(0x60));
    let lh = g.line_h;
    let content = (view.rows.len() as f32 * lh
        + if opts.scroll_beyond {
            g.text.h - lh
        } else {
            0.0
        })
    .max(g.text.h);
    let rows = view.rows.len().max(1) as f32;
    // Overview ruler marks.
    let mark_y = |line: usize| -> f32 {
        let r = view.rows.row_of(line, 0) as f32;
        vs.y + (r / rows) * vs.h
    };
    for (a, b, mark) in &entry.git {
        let col = match mark {
            GitMark::Added => c.git_added,
            GitMark::Modified => c.git_modified,
            GitMark::Deleted => c.git_deleted,
        };
        let y0 = mark_y(*a);
        let y1 = mark_y(b + 1).max(y0 + 2.0);
        draw::rect(p, Rect::new(vs.x + 1.0, y0, 3.0, y1 - y0), col);
    }
    for (a, _) in view.find.matches.iter().take(5000) {
        if !view.find.visible {
            break;
        }
        let (l, _) = doc.pos_to_lc(*a);
        draw::rect(p, Rect::new(vs.x + 5.0, mark_y(l), 4.0, 2.0), c.find_match);
    }
    for d in &entry.diags {
        let col = match d.severity {
            1 => c.error,
            2 => c.warning,
            _ => continue,
        };
        draw::rect(p, Rect::new(vs.x + 9.0, mark_y(d.start.0), 5.0, 3.0), col);
    }
    for s in &view.sels {
        let (l, _) = doc.pos_to_lc(s.head);
        draw::rect(
            p,
            Rect::new(vs.x + 1.0, mark_y(l), vs.w - 2.0, 2.0),
            c.foreground_dim.with_alpha(0xA0),
        );
    }
    if content > g.text.h + 1.0 {
        let h = (vs.h * g.text.h / content).max(20.0);
        let y = vs.y + (vs.h - h) * (view.scroll_y / (content - g.text.h).max(1.0)).min(1.0);
        let hover = view.hover_point.is_some_and(|hp| vs.contains(hp));
        let hot = hover || matches!(view.drag, crate::wb::editor::Drag::Scrollbar { .. });
        draw::thumb(p, Rect::new(vs.x + 1.0, y, vs.w - 1.0, h), hot, c);
    }
    // Horizontal.
    if g.wrap_cols == 0 && g.max_width > g.text.w {
        let hs = g.hscroll;
        let w = (hs.w * hs.w / g.max_width).max(20.0);
        let x = hs.x + (hs.w - w) * (view.scroll_x / (g.max_width - hs.w).max(1.0)).min(1.0);
        let hover = view.hover_point.is_some_and(|hp| hs.contains(hp));
        if hover || view.scroll_x > 0.0 {
            draw::rect(
                p,
                Rect::new(x, hs.y + 2.0, w, hs.h - 2.0),
                if hover {
                    c.scrollbar_hover
                } else {
                    c.scrollbar
                },
            );
        }
    }
}

/// Rectangles of the find widget's parts.
pub struct FindLayout {
    pub frame: Rect,
    pub toggle: Rect,
    pub input: Rect,
    pub case: Rect,
    pub word: Rect,
    pub regex: Rect,
    pub count: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub in_sel: Rect,
    pub close: Rect,
    pub replace: Rect,
    pub preserve: Rect,
    pub replace_one: Rect,
    pub replace_all: Rect,
}

pub fn find_layout(view: &TextView) -> FindLayout {
    let g = view.geo;
    let w = 430.0f32.min(g.rect.w - 40.0).max(200.0);
    let h = if view.find.replace { 66.0 } else { 34.0 };
    let x = g.vscroll.x - w - 14.0 - g.minimap.w.min(0.0);
    let frame = Rect::new(x, g.rect.y, w, h);
    let toggle = Rect::new(frame.x + 2.0, frame.y + 4.0, 16.0, h - 8.0);
    let input_w = w - 22.0 - 160.0;
    let input = Rect::new(frame.x + 22.0, frame.y + 5.0, input_w, 24.0);
    let opt = |i: f32| {
        Rect::new(
            input.right() - 3.0 - (3.0 - i) * 22.0,
            input.y + 2.0,
            20.0,
            20.0,
        )
    };
    let count = Rect::new(input.right() + 4.0, frame.y + 5.0, 70.0, 24.0);
    let bx = count.right();
    let b = |i: f32| Rect::new(bx + i * 22.0, frame.y + 7.0, 20.0, 20.0);
    let replace = Rect::new(input.x, frame.y + 37.0, input_w, 24.0);
    let rb = |i: f32| {
        Rect::new(
            replace.right() + 4.0 + i * 22.0,
            replace.y + 2.0,
            20.0,
            20.0,
        )
    };
    FindLayout {
        frame,
        toggle,
        input,
        case: opt(0.0),
        word: opt(1.0),
        regex: opt(2.0),
        count,
        prev: b(0.0),
        next: b(1.0),
        in_sel: b(2.0),
        close: b(3.0),
        replace,
        preserve: Rect::new(replace.right() - 23.0, replace.y + 2.0, 20.0, 20.0),
        replace_one: rb(0.0),
        replace_all: rb(1.0),
    }
}

fn paint_find(p: &mut Painter<'_>, c: &Colors, m: &Metrics, view: &mut TextView) {
    let l = find_layout(view);
    view.geo.find = l.frame;
    let f = &view.find;
    let hp = view.hover_point.unwrap_or(Point::new(-1.0, -1.0));
    p.shadow(l.frame, 0.0);
    draw::rect(p, l.frame, c.widget_bg);
    draw::rect(
        p,
        Rect::new(l.frame.x, l.frame.y, 3.0, l.frame.h),
        if f.focused { c.accent } else { c.widget_bg },
    );
    draw::icon16(
        p,
        l.toggle,
        if f.replace {
            "chevron-down"
        } else {
            "chevron-right"
        },
        c.foreground,
    );
    let focus_q = f.focused && !f.focus_replace;
    draw::input(
        p,
        l.input,
        &f.query.text,
        tr("Suchen"),
        Some(f.query.caret),
        Some(f.query.selection()),
        focus_q,
        c,
        m.ui,
    );
    if f.error {
        draw::outline(p, l.input, 2.0, c.error);
    }
    draw::tool(
        p,
        l.case,
        "case",
        l.case.contains(hp),
        f.opts.case_sensitive,
        c,
    );
    draw::tool(p, l.word, "word", l.word.contains(hp), f.opts.whole_word, c);
    draw::tool(p, l.regex, "regex", l.regex.contains(hp), f.opts.regex, c);
    let count = if f.query.text.is_empty() {
        tr("Keine Ergebnisse").to_owned()
    } else if f.matches.is_empty() {
        tr("Keine Ergebnisse").to_owned()
    } else {
        tr!(
            "{a} von {b}",
            a = f.current.map_or("?".to_owned(), |i| (i + 1).to_string()),
            b = f.matches.len()
        )
    };
    let ccol = if !f.query.text.is_empty() && f.matches.is_empty() {
        c.error
    } else {
        c.foreground
    };
    draw::label(p, l.count, &count, m.ui_small, ccol);
    draw::tool(p, l.prev, "arrow-up", l.prev.contains(hp), false, c);
    draw::tool(p, l.next, "arrow-down", l.next.contains(hp), false, c);
    draw::tool(
        p,
        l.in_sel,
        "selection",
        l.in_sel.contains(hp),
        f.scope.is_some(),
        c,
    );
    draw::tool(p, l.close, "close", l.close.contains(hp), false, c);
    if f.replace {
        let focus_r = f.focused && f.focus_replace;
        draw::input(
            p,
            l.replace,
            &f.replace_with.text,
            tr("Ersetzen"),
            Some(f.replace_with.caret),
            Some(f.replace_with.selection()),
            focus_r,
            c,
            m.ui,
        );
        draw::tool(
            p,
            l.preserve,
            "preserve-case",
            l.preserve.contains(hp),
            f.opts.preserve_case,
            c,
        );
        draw::tool(
            p,
            l.replace_one,
            "replace",
            l.replace_one.contains(hp),
            false,
            c,
        );
        draw::tool(
            p,
            l.replace_all,
            "replace-all",
            l.replace_all.contains(hp),
            false,
            c,
        );
    }
}
