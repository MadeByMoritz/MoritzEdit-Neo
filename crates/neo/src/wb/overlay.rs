// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Things drawn above everything: context menus, dialogs, notifications,
//! tooltips, the quick input, completion lists and hovers.

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::widget::PaintCx;
use orbit_kit::Cx;

use crate::wb::draw::{self, label, line_text};
use crate::wb::{Content, Workbench};

/// A context menu: (label, command); an empty label is a separator.
#[derive(Debug, Clone)]
pub struct ContextMenu {
    pub pos: Point,
    pub items: Vec<(String, String)>,
    pub hot: Option<usize>,
}

/// A modal question with buttons that run commands.
#[derive(Debug, Clone)]
pub struct Modal {
    pub title: String,
    pub text: String,
    /// (label, command); the first is the default, the last cancels.
    pub buttons: Vec<(String, String)>,
    pub kind: u8,
    pub hot: usize,
}

const ITEM_H: f32 = 26.0;
const SEP_H: f32 = 9.0;

pub fn open_context(wb: &mut Workbench, pos: Point, items: Vec<(String, String)>) {
    wb.context = Some(ContextMenu {
        pos,
        items,
        hot: None,
    });
}

pub fn ask(wb: &mut Workbench, kind: u8, title: &str, text: &str, buttons: Vec<(String, String)>) {
    wb.message = Some(Modal {
        title: title.to_owned(),
        text: text.to_owned(),
        buttons,
        kind,
        hot: 0,
    });
}

fn menu_rect(wb: &Workbench, m: &ContextMenu) -> (Rect, Vec<Rect>) {
    let w = 260.0;
    let h: f32 = m
        .items
        .iter()
        .map(|(l, _)| if l.is_empty() { SEP_H } else { ITEM_H })
        .sum::<f32>()
        + 8.0;
    let mut x = m.pos.x;
    let mut y = m.pos.y;
    let r = wb.rect;
    if x + w > r.right() {
        x = (r.right() - w - 4.0).max(r.x);
    }
    if y + h > r.bottom() {
        y = (r.bottom() - h - 4.0).max(r.y);
    }
    y = y.max(r.y);
    let frame = Rect::new(x, y, w, h);
    let mut rows = Vec::new();
    let mut yy = y + 4.0;
    for (l, _) in &m.items {
        let hh = if l.is_empty() { SEP_H } else { ITEM_H };
        rows.push(Rect::new(x + 4.0, yy, w - 8.0, hh));
        yy += hh;
    }
    (frame, rows)
}

pub fn editor_context(wb: &mut Workbench, pos: Point) {
    let k = |wb: &Workbench, c: &str| {
        wb.keymap
            .key_for(c)
            .map(|k| k.display())
            .unwrap_or_default()
    };
    let _ = k;
    let items = vec![
        (
            tr("Gehe zu Definition").to_owned(),
            "editor.action.revealDefinition".to_owned(),
        ),
        (
            tr("Gehe zu Verweisen").to_owned(),
            "editor.action.goToReferences".to_owned(),
        ),
        (
            tr("Einsehen: Definition").to_owned(),
            "editor.action.peekDefinition".to_owned(),
        ),
        (String::new(), String::new()),
        (
            tr("Symbol umbenennen").to_owned(),
            "editor.action.rename".to_owned(),
        ),
        (
            tr("Alle Vorkommen ändern").to_owned(),
            "editor.action.changeAll".to_owned(),
        ),
        (
            tr("Dokument formatieren").to_owned(),
            "editor.action.formatDocument".to_owned(),
        ),
        (
            tr("Schnelle Korrektur …").to_owned(),
            "editor.action.quickFix".to_owned(),
        ),
        (String::new(), String::new()),
        (
            tr("Ausschneiden").to_owned(),
            "editor.action.clipboardCutAction".to_owned(),
        ),
        (
            tr("Kopieren").to_owned(),
            "editor.action.clipboardCopyAction".to_owned(),
        ),
        (
            tr("Einfügen").to_owned(),
            "editor.action.clipboardPasteAction".to_owned(),
        ),
        (String::new(), String::new()),
        (
            tr("Zeilenkommentar umschalten").to_owned(),
            "editor.action.commentLine".to_owned(),
        ),
        (
            tr("Ausgewählten Text im Terminal ausführen").to_owned(),
            "workbench.action.terminal.runSelectedText".to_owned(),
        ),
        (
            tr("Haltepunkt umschalten").to_owned(),
            "editor.debug.action.toggleBreakpoint".to_owned(),
        ),
        (String::new(), String::new()),
        (
            tr("Befehlspalette …").to_owned(),
            "workbench.action.showCommands".to_owned(),
        ),
    ];
    open_context(wb, pos, items);
}

pub fn context_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(m) = wb.context.as_mut() else {
        return false;
    };
    let n = m.items.len();
    let step = |from: Option<usize>, fwd: bool, items: &[(String, String)]| -> Option<usize> {
        let mut i = from.unwrap_or(if fwd { n - 1 } else { 0 });
        for _ in 0..n {
            i = if fwd { (i + 1) % n } else { (i + n - 1) % n };
            if !items[i].0.is_empty() {
                return Some(i);
            }
        }
        None
    };
    match k.keysym {
        Keysym::ESCAPE => wb.context = None,
        Keysym::UP => m.hot = step(m.hot, false, &m.items),
        Keysym::DOWN => m.hot = step(m.hot, true, &m.items),
        s if s.is_enter() => {
            if let Some(i) = m.hot {
                let cmd = m.items[i].1.clone();
                wb.context = None;
                run_item(wb, cx, &cmd);
            }
        }
        _ => {}
    }
    true
}

fn run_item(wb: &mut Workbench, cx: &mut Cx<'_>, cmd: &str) {
    if cmd.is_empty() {
        return;
    }
    let (id, arg) = match cmd.split_once('|') {
        Some((i, a)) => (i.to_owned(), Some(serde_json::Value::from(a))),
        None => (cmd.to_owned(), None),
    };
    wb.run(cx, &id, arg);
}

pub fn context_press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, _button: MouseButton) {
    let Some(m) = wb.context.clone() else {
        return;
    };
    let (frame, rows) = menu_rect(wb, &m);
    wb.context = None;
    if !frame.contains(pos) {
        return;
    }
    for (i, r) in rows.iter().enumerate() {
        if r.contains(pos) && !m.items[i].0.is_empty() {
            run_item(wb, cx, &m.items[i].1);
            return;
        }
    }
}

fn modal_layout(wb: &Workbench, m: &Modal) -> (Rect, Vec<Rect>) {
    let w = 460.0f32.min(wb.rect.w - 40.0);
    let lines = m.text.lines().count().max(1) as f32;
    let h = 92.0 + lines * 20.0 + 44.0;
    let frame = Rect::new(wb.rect.x + (wb.rect.w - w) / 2.0, wb.rect.y + 60.0, w, h);
    let mut buttons = Vec::new();
    let bw = 120.0;
    let mut x =
        frame.right() - 16.0 - bw * m.buttons.len() as f32 - 8.0 * (m.buttons.len() as f32 - 1.0);
    for _ in &m.buttons {
        buttons.push(Rect::new(x, frame.bottom() - 44.0, bw, 28.0));
        x += bw + 8.0;
    }
    (frame, buttons)
}

pub fn modal_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(m) = wb.message.as_mut() else {
        return false;
    };
    let n = m.buttons.len();
    match k.keysym {
        Keysym::ESCAPE => {
            let cmd = m.buttons.last().map(|b| b.1.clone()).unwrap_or_default();
            wb.message = None;
            run_item(wb, cx, &cmd);
        }
        Keysym::LEFT | Keysym::ISO_LEFT_TAB => m.hot = (m.hot + n - 1) % n.max(1),
        Keysym::RIGHT | Keysym::TAB => m.hot = (m.hot + 1) % n.max(1),
        s if s.is_enter() || s == Keysym::SPACE => {
            let cmd = m
                .buttons
                .get(m.hot)
                .map(|b| b.1.clone())
                .unwrap_or_default();
            wb.message = None;
            run_item(wb, cx, &cmd);
        }
        _ => {}
    }
    true
}

pub fn modal_press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    let Some(m) = wb.message.clone() else {
        return;
    };
    let (_, buttons) = modal_layout(wb, &m);
    for (i, r) in buttons.iter().enumerate() {
        if r.contains(pos) {
            wb.message = None;
            run_item(wb, cx, &m.buttons[i].1);
            return;
        }
    }
}

fn note_rects(wb: &Workbench) -> Vec<Rect> {
    let w = 420.0f32.min(wb.rect.w - 20.0);
    let mut y = wb.regions.status.y - 12.0;
    let mut out = Vec::new();
    for n in wb.notes.iter().rev() {
        let lines = (n.text.chars().count() as f32 / 55.0)
            .ceil()
            .clamp(1.0, 6.0);
        let h = 24.0 + lines * 18.0 + if n.actions.is_empty() { 0.0 } else { 34.0 };
        y -= h;
        out.push(Rect::new(wb.rect.right() - w - 12.0, y, w, h));
        y -= 6.0;
    }
    out.reverse();
    out
}

pub fn notes_press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) -> bool {
    let rects = note_rects(wb);
    for (i, r) in rects.iter().enumerate() {
        if r.contains(pos) {
            let close = Rect::new(r.right() - 26.0, r.y + 4.0, 22.0, 22.0);
            let actions = wb.notes[i].actions.clone();
            if close.contains(pos) {
                wb.notes.remove(i);
                return true;
            }
            let mut x = r.right() - 8.0;
            for (label, cmd) in actions.iter().rev() {
                let w = label.chars().count() as f32 * 7.5 + 24.0;
                x -= w;
                if Rect::new(x, r.bottom() - 32.0, w, 24.0).contains(pos) {
                    wb.notes.remove(i);
                    run_item(wb, cx, cmd);
                    return true;
                }
                x -= 8.0;
            }
            return true;
        }
    }
    false
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, _pcx: &PaintCx) {
    let c = wb.colors.clone();
    let m = wb.m;
    // Editor popups: completion, hover, signature help.
    for gi in 0..wb.groups.len() {
        paint_editor_popups(wb, p, gi);
    }
    // Notifications.
    let rects = note_rects(wb);
    for (i, r) in rects.iter().enumerate() {
        let n = wb.notes[i].clone();
        draw::floating(p, *r, &c);
        let (icon, col) = match n.kind {
            1 => ("error", c.error),
            2 => ("warning", c.warning),
            _ => ("info", c.info),
        };
        draw::icon16(p, Rect::new(r.x + 10.0, r.y + 6.0, 16.0, 18.0), icon, col);
        let mut y = r.y + 6.0;
        for line in wrap(&n.text, 55) {
            label(
                p,
                Rect::new(r.x + 34.0, y, r.w - 64.0, 18.0),
                &line,
                m.ui,
                c.foreground,
            );
            y += 18.0;
        }
        draw::tool(
            p,
            Rect::new(r.right() - 26.0, r.y + 4.0, 22.0, 22.0),
            "close",
            Rect::new(r.right() - 26.0, r.y + 4.0, 22.0, 22.0).contains(wb.pointer),
            false,
            &c,
        );
        let mut x = r.right() - 8.0;
        for (i2, (lbl, _)) in n.actions.iter().enumerate().rev() {
            let w = lbl.chars().count() as f32 * 7.5 + 24.0;
            x -= w;
            let br = Rect::new(x, r.bottom() - 32.0, w, 24.0);
            draw::plastic_button(p, br, lbl, i2 == 0, br.contains(wb.pointer), &c, m.ui);
            x -= 8.0;
        }
    }
    // Quick input.
    if wb.quick.is_some() {
        crate::wb::quick::paint(wb, p);
    }
    // Context menu.
    if let Some(menu) = wb.context.clone() {
        let (frame, rows) = menu_rect(wb, &menu);
        p.shadow(frame, 8.0);
        draw::round(p, frame, 8.0, c.menu_bg);
        draw::outline(p, frame, 8.0, c.border);
        for (i, r) in rows.iter().enumerate() {
            let (lbl, cmd) = &menu.items[i];
            if lbl.is_empty() {
                draw::hline(p, r.x + 6.0, r.y + 4.0, r.w - 12.0, c.border);
                continue;
            }
            let hot = menu.hot == Some(i) || r.contains(wb.pointer);
            if hot {
                draw::glass(p, *r, true, true, &c);
            }
            line_text(
                p,
                r.x + 20.0,
                r.y,
                r.h,
                *r,
                lbl,
                m.ui,
                if hot { c.list_active_fg } else { c.foreground },
            );
            let id = cmd.split('|').next().unwrap_or("");
            if let Some(k) = wb.keymap.key_for(id) {
                draw::label_end(
                    p,
                    Rect::new(r.x, r.y, r.w - 12.0, r.h),
                    &k.display(),
                    m.ui_small,
                    c.foreground_dim,
                );
            }
        }
    }
    // Modal dialog.
    if let Some(md) = wb.message.clone() {
        draw::rect(p, wb.rect, c.widget_shadow.with_alpha(0x50));
        let (frame, buttons) = modal_layout(wb, &md);
        draw::floating(p, frame, &c);
        let (icon, col) = match md.kind {
            1 => ("error", c.error),
            2 => ("warning", c.warning),
            _ => ("info", c.info),
        };
        draw::icon(
            p,
            Rect::new(frame.x + 20.0, frame.y + 20.0, 32.0, 32.0),
            icon,
            col,
        );
        label(
            p,
            Rect::new(frame.x + 68.0, frame.y + 18.0, frame.w - 84.0, 24.0),
            &md.title,
            m.ui_bold,
            c.foreground,
        );
        let mut y = frame.y + 48.0;
        for line in md.text.lines() {
            label(
                p,
                Rect::new(frame.x + 68.0, y, frame.w - 84.0, 20.0),
                line,
                m.ui,
                c.foreground_dim,
            );
            y += 20.0;
        }
        for (i, r) in buttons.iter().enumerate() {
            draw::plastic_button(
                p,
                *r,
                &md.buttons[i].0,
                i == md.hot,
                r.contains(wb.pointer),
                &c,
                m.ui,
            );
        }
    }
    // Tooltip.
    if let Some((text, at)) = wb.tooltip.clone() {
        if wb.context.is_none() && wb.message.is_none() {
            let w = p.measure(&text, m.ui_small) + 16.0;
            let x = at.x.min(wb.rect.right() - w - 4.0).max(wb.rect.x);
            let y = at.y.max(wb.rect.y);
            let r = Rect::new(x, y, w, 24.0);
            draw::floating(p, r, &c);
            draw::label_center(p, r, &text, m.ui_small, c.foreground);
        }
    }
}

pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split(' ') {
            if line.chars().count() + word.chars().count() + 1 > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out
}

fn paint_editor_popups(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize) {
    let c = wb.colors.clone();
    let m = wb.m;
    let wrect = wb.rect;
    let syn = wb.syn_theme.clone();
    let Some(Content::Text(v)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let lang = wb
        .docs
        .get(&v.doc)
        .map(|d| d.doc.lang.clone())
        .unwrap_or_default();
    // Signature help above the caret.
    if let Some(sig) = &v.signature {
        if let Some(d) = wb.docs.get(&v.doc) {
            let (x, y) = v.pos_to_xy(&d.doc, v.primary_sel().head);
            let w = (p.measure(&sig.label, m.code) + 20.0).min(wrect.w - 20.0);
            let docl: Vec<String> = wrap(&sig.doc, 80).into_iter().take(4).collect();
            let h = 26.0 + docl.len() as f32 * 18.0;
            let r = Rect::new(
                x.min(wrect.right() - w - 4.0),
                (y - h - 4.0).max(wrect.y),
                w,
                h,
            );
            draw::floating(p, r, &c);
            p.text_at(r.x + 10.0, r.y + 4.0, r, &sig.label, m.code, c.foreground);
            if let Some((a, b)) = sig.active_param {
                let pre: String = sig.label.chars().take(a).collect();
                let par: String = sig
                    .label
                    .chars()
                    .skip(a)
                    .take(b.saturating_sub(a))
                    .collect();
                let px = p.measure(&pre, m.code);
                p.text_at(
                    r.x + 10.0 + px,
                    r.y + 4.0,
                    r,
                    &par,
                    m.code_bold,
                    c.accent_soft,
                );
                let pw = p.measure(&par, m.code);
                draw::hline(p, r.x + 10.0 + px, r.y + 22.0, pw, c.accent_soft);
            }
            let mut yy = r.y + 26.0;
            for l in docl {
                label(
                    p,
                    Rect::new(r.x + 10.0, yy, r.w - 20.0, 18.0),
                    &l,
                    m.ui_small,
                    c.foreground_dim,
                );
                yy += 18.0;
            }
        }
    }
    // Completion list.
    if let Some(comp) = &v.completion {
        let rows = comp.shown.len().min(12);
        let w = 430.0;
        let rh = 22.0;
        let h = rows as f32 * rh + 4.0;
        let mut y = comp.anchor.y;
        if y + h > wrect.bottom() {
            y = comp.anchor.y - v.geo.line_h - h;
        }
        let r = Rect::new(comp.anchor.x.min(wrect.right() - w - 4.0), y, w, h);
        draw::floating(p, r, &c);
        let start = comp
            .selected
            .saturating_sub(rows.saturating_sub(1))
            .min(comp.shown.len().saturating_sub(rows));
        for (k, idx) in comp.shown.iter().skip(start).take(rows).enumerate() {
            let it = &comp.items[*idx];
            let rr = Rect::new(r.x + 2.0, r.y + 2.0 + k as f32 * rh, r.w - 4.0, rh);
            if start + k == comp.selected {
                draw::rect(p, rr, c.list_active);
            }
            let (icon, col) = crate::wb::lsp_ui::completion_icon(&c, it.kind);
            draw::icon16(p, Rect::new(rr.x + 4.0, rr.y, 16.0, rh), icon, col);
            line_text(
                p,
                rr.x + 26.0,
                rr.y,
                rh,
                rr,
                &it.label,
                m.code,
                c.foreground,
            );
            if !it.detail.is_empty() && (start + k == comp.selected || comp.details) {
                let lw = p.measure(&it.label, m.code);
                let dr = Rect::new(rr.x + 34.0 + lw, rr.y, (rr.w - lw - 40.0).max(0.0), rh);
                draw::label_end(p, dr, &it.detail, m.ui_small, c.foreground_dim);
            }
        }
        // Documentation of the selected item beside the list.
        if let Some(it) = comp
            .shown
            .get(comp.selected)
            .and_then(|i| comp.items.get(*i))
        {
            if !it.doc.is_empty() {
                let lines: Vec<String> = wrap(&it.doc, 50).into_iter().take(16).collect();
                let dh = 12.0 + lines.len() as f32 * 18.0;
                let dx = if r.right() + 330.0 < wrect.right() {
                    r.right() + 2.0
                } else {
                    r.x - 332.0
                };
                let dr = Rect::new(dx, r.y, 330.0, dh);
                draw::floating(p, dr, &c);
                let mut yy = dr.y + 6.0;
                for l in lines {
                    label(
                        p,
                        Rect::new(dr.x + 10.0, yy, dr.w - 20.0, 18.0),
                        &l,
                        m.ui_small,
                        c.foreground,
                    );
                    yy += 18.0;
                }
            }
        }
    }
    // Hover.
    if let Some(h) = &v.hover {
        let blocks = crate::wb::pages::markdown_lines(&h.text, &lang, &syn);
        let lines: Vec<_> = blocks.into_iter().take(24).collect();
        let w = 520.0f32.min(wrect.w - 20.0);
        let hh = 12.0 + lines.len() as f32 * 19.0;
        let mut y = h.anchor.y - hh - 8.0;
        if y < wrect.y {
            y = h.anchor.y + v.geo.line_h + 4.0;
        }
        let r = Rect::new(
            h.anchor.x.min(wrect.right() - w - 4.0).max(wrect.x),
            y,
            w,
            hh,
        );
        draw::floating(p, r, &c);
        let mut yy = r.y + 6.0;
        for l in lines {
            crate::wb::pages::paint_md_line(
                p,
                &c,
                &m,
                Rect::new(r.x + 10.0, yy, r.w - 20.0, 19.0),
                &l,
                true,
            );
            yy += 19.0;
        }
    }
}
