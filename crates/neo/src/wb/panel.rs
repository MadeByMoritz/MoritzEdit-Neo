// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The panel below the editors: problems, output, debug console and
//! terminals.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, Modifiers, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::widget::PaintCx;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::wb::draw::{self, label, line_text};
use crate::wb::field::{LineInput, Outcome};
use crate::wb::terminal::{self, TermView};

use crate::wb::{overlay, Diag, Focus, Workbench};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Problems,
    Output,
    DebugConsole,
    Terminal,
}

pub struct PanelState {
    pub visible: bool,
    pub height: f32,
    pub maximized: bool,
    pub tab: PanelTab,
    pub terminals: Vec<TermView>,
    pub active_term: usize,
    pub next_term: u64,
    pub channels: Vec<(String, Vec<String>)>,
    pub channel: usize,
    pub output_scroll: f32,
    pub output_follow: bool,
    pub problems_scroll: f32,
    pub problems_sel: usize,
    pub problems_filter: LineInput,
    /// Diagnostics of files that are not open.
    pub problems: HashMap<PathBuf, Vec<Diag>>,
    pub status_text: Option<(String, Instant)>,
    pub cell: (f32, f32),
    pub console: Vec<(u8, String)>,
    pub console_input: LineInput,
    pub console_scroll: f32,
    pub collapsed_files: Vec<PathBuf>,
    /// Komet's fonts, shared by all terminals.
    pub fonts: Option<std::rc::Rc<std::cell::RefCell<komet::font::Fonts>>>,
    pub blink_timer: bool,
    /// Last text searched in the terminal.
    pub term_find: String,
}

impl PanelState {
    pub fn new(height: f32, visible: bool) -> Self {
        Self {
            visible,
            height,
            maximized: false,
            tab: PanelTab::Terminal,
            terminals: Vec::new(),
            active_term: 0,
            next_term: 1,
            channels: vec![("MoritzEdit".to_owned(), Vec::new())],
            channel: 0,
            output_scroll: 0.0,
            output_follow: true,
            problems_scroll: 0.0,
            problems_sel: 0,
            problems_filter: LineInput::default(),
            problems: HashMap::new(),
            status_text: None,
            cell: (8.0, 18.0),
            console: Vec::new(),
            console_input: LineInput::default(),
            console_scroll: 0.0,
            collapsed_files: Vec::new(),
            fonts: None,
            blink_timer: false,
            term_find: String::new(),
        }
    }

    /// Append to an output channel.
    pub fn log(&mut self, channel: &str, text: &str) {
        let i = match self.channels.iter().position(|(n, _)| n == channel) {
            Some(i) => i,
            None => {
                self.channels.push((channel.to_owned(), Vec::new()));
                self.channels.len() - 1
            }
        };
        let lines = &mut self.channels[i].1;
        for l in text.lines() {
            lines.push(l.to_owned());
        }
        if lines.len() > 20_000 {
            let cut = lines.len() - 20_000;
            lines.drain(..cut);
        }
    }
}

const TABS: [PanelTab; 4] = [
    PanelTab::Problems,
    PanelTab::Output,
    PanelTab::DebugConsole,
    PanelTab::Terminal,
];

fn tab_title(t: PanelTab) -> &'static str {
    match t {
        PanelTab::Problems => tr("Probleme"),
        PanelTab::Output => tr("Ausgabe"),
        PanelTab::DebugConsole => tr("Debugkonsole"),
        PanelTab::Terminal => tr("Terminal"),
    }
}

/// All problems: (path, diagnostics).
pub fn all_problems(wb: &Workbench) -> Vec<(PathBuf, Vec<Diag>)> {
    let mut out: Vec<(PathBuf, Vec<Diag>)> = Vec::new();
    for d in wb.docs.values() {
        if d.diags.is_empty() {
            continue;
        }
        let p = d
            .doc
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from(d.doc.name()));
        out.push((p, d.diags.clone()));
    }
    for (p, ds) in &wb.panel.problems {
        if ds.is_empty() || out.iter().any(|(q, _)| q == p) {
            continue;
        }
        out.push((p.clone(), ds.clone()));
    }
    let filter = wb.panel.problems_filter.text.to_lowercase();
    if !filter.is_empty() {
        for (p, ds) in &mut out {
            let ps = p.to_string_lossy().to_lowercase();
            ds.retain(|d| ps.contains(&filter) || d.message.to_lowercase().contains(&filter));
        }
        out.retain(|(_, ds)| !ds.is_empty());
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, ds) in &mut out {
        ds.sort_by_key(|d| (d.severity, d.start));
    }
    out
}

pub fn counts(wb: &Workbench) -> (usize, usize, usize) {
    let mut e = 0;
    let mut w = 0;
    let mut i = 0;
    for (_, ds) in all_problems(wb) {
        for d in ds {
            match d.severity {
                1 => e += 1,
                2 => w += 1,
                _ => i += 1,
            }
        }
    }
    (e, w, i)
}

fn tab_rects(wb: &Workbench, p: Option<&mut Painter<'_>>) -> Vec<(PanelTab, Rect)> {
    let r = wb.regions.panel;
    let mut x = r.x + 12.0;
    let mut out = Vec::new();
    let mut p = p;
    for t in TABS {
        let title = tab_title(t).to_uppercase();
        let w = match p.as_deref_mut() {
            Some(pp) => pp.measure(&title, wb.m.ui_small),
            None => title.chars().count() as f32 * 6.5,
        } + 20.0;
        out.push((t, Rect::new(x, r.y + 1.0, w, 34.0)));
        x += w;
    }
    out
}

fn actions(wb: &Workbench) -> Vec<(Rect, &'static str, &'static str)> {
    let r = wb.regions.panel;
    let y = r.y + 6.0;
    let mut v = vec![
        (
            Rect::new(r.right() - 28.0, y, 24.0, 24.0),
            "close",
            "workbench.action.togglePanel",
        ),
        (
            Rect::new(r.right() - 54.0, y, 24.0, 24.0),
            if wb.panel.maximized {
                "restore"
            } else {
                "maximize"
            },
            "workbench.action.toggleMaximizedPanel",
        ),
    ];
    match wb.panel.tab {
        PanelTab::Terminal => {
            v.push((
                Rect::new(r.right() - 84.0, y, 24.0, 24.0),
                "trash",
                "workbench.action.terminal.kill",
            ));
            v.push((
                Rect::new(r.right() - 110.0, y, 24.0, 24.0),
                "split",
                "workbench.action.terminal.split",
            ));
            v.push((
                Rect::new(r.right() - 136.0, y, 24.0, 24.0),
                "plus",
                "workbench.action.terminal.new",
            ));
        }
        PanelTab::Output => {
            v.push((
                Rect::new(r.right() - 84.0, y, 24.0, 24.0),
                "clear-all",
                "output.clear",
            ));
            v.push((
                Rect::new(r.right() - 110.0, y, 24.0, 24.0),
                "list-flat",
                "output.pickChannel",
            ));
        }
        PanelTab::DebugConsole => {
            v.push((
                Rect::new(r.right() - 84.0, y, 24.0, 24.0),
                "clear-all",
                "debugConsole.clear",
            ));
        }
        PanelTab::Problems => {
            v.push((
                Rect::new(r.right() - 84.0, y, 24.0, 24.0),
                "collapse-all",
                "problems.collapseAll",
            ));
        }
    }
    v
}

pub fn body(wb: &Workbench) -> Rect {
    let r = wb.regions.panel;
    Rect::new(r.x, r.y + 36.0, r.w, (r.h - 36.0).max(0.0))
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx) {
    let r = wb.regions.panel;
    if r.h <= 0.0 {
        return;
    }
    let c = wb.colors.clone();
    let m = wb.m;
    p.push_clip(r);
    draw::rect(p, r, c.panel_bg);
    draw::chrome(p, Rect::new(r.x, r.y, r.w, 36.0), &c, c.panel_bg);
    for (t, tr_) in tab_rects(wb, Some(p)) {
        let active = t == wb.panel.tab;
        let col = if active {
            c.foreground
        } else {
            c.foreground_dim
        };
        draw::label_center(p, tr_, &tab_title(t).to_uppercase(), m.ui_small, col);
        if active {
            draw::underline_glow(
                p,
                Rect::new(tr_.x + 2.0, tr_.y + 6.0, tr_.w - 4.0, tr_.h - 8.0),
                c.accent,
            );
        }
        if t == PanelTab::Problems {
            let (e, w, i) = counts(wb);
            let n = e + w + i;
            if n > 0 {
                draw::badge(p, Point::new(tr_.right() + 2.0, tr_.y + 16.0), n, &c);
            }
        }
    }
    for (ar, icon, _) in actions(wb) {
        draw::tool(p, ar, icon, ar.contains(wb.pointer), false, &c);
    }
    let b = body(wb);
    let focused = wb.focus == Focus::Panel && pcx.window_active;
    match wb.panel.tab {
        PanelTab::Terminal => paint_terminals(wb, p, pcx, b),
        PanelTab::Output => paint_output(wb, p, b),
        PanelTab::Problems => paint_problems(wb, p, b, focused),
        PanelTab::DebugConsole => paint_console(wb, p, b, focused),
    }
    p.pop_clip();
}

pub fn term_list_w(wb: &Workbench) -> f32 {
    if wb.panel.terminals.len() > 1 {
        160.0
    } else {
        0.0
    }
}

fn paint_terminals(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx, b: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    if wb.panel.terminals.is_empty() {
        draw::label(
            p,
            Rect::new(b.x + 16.0, b.y + 8.0, b.w, 22.0),
            tr("Kein Terminal geöffnet. Strg+Umschalt+` öffnet eines."),
            m.ui,
            c.foreground_dim,
        );
        return;
    }
    let list_w = term_list_w(wb);
    let tr_ = Rect::new(b.x, b.y, b.w - list_w, b.h);
    let i = wb.panel.active_term.min(wb.panel.terminals.len() - 1);
    terminal::paint(wb, p, pcx, tr_, i);
    if list_w > 0.0 {
        let lr = Rect::new(b.right() - list_w, b.y, list_w, b.h);
        draw::rect(p, lr, c.panel_bg);
        draw::vline(p, lr.x, lr.y, lr.h, c.panel_border);
        for (k, t) in wb.panel.terminals.iter().enumerate() {
            let rr = Rect::new(lr.x, lr.y + k as f32 * 22.0, lr.w, 22.0);
            if k == i {
                draw::rect(p, rr, c.list_inactive);
            } else if rr.contains(wb.pointer) {
                draw::rect(p, rr, c.list_hover);
            }
            draw::icon16(
                p,
                Rect::new(rr.x + 6.0, rr.y, 16.0, rr.h),
                if t.task.is_some() { "play" } else { "terminal" },
                c.foreground_dim,
            );
            let name = t.label();
            label(
                p,
                Rect::new(rr.x + 26.0, rr.y, rr.w - 30.0, rr.h),
                &name,
                m.ui,
                c.foreground,
            );
        }
    }
}

fn paint_output(wb: &mut Workbench, p: &mut Painter<'_>, b: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let ch = wb
        .panel
        .channel
        .min(wb.panel.channels.len().saturating_sub(1));
    let name = wb
        .panel
        .channels
        .get(ch)
        .map(|x| x.0.clone())
        .unwrap_or_default();
    let hr = Rect::new(b.right() - 380.0, b.y - 32.0, 230.0, 24.0);
    draw::label_end(p, hr, &name, m.ui_small, c.foreground_dim);
    let lines = wb
        .panel
        .channels
        .get(ch)
        .map(|x| x.1.clone())
        .unwrap_or_default();
    let lh = m.line_h;
    let total = lines.len() as f32 * lh;
    if wb.panel.output_follow {
        wb.panel.output_scroll = (total - b.h + 8.0).max(0.0);
    }
    let first = (wb.panel.output_scroll / lh) as usize;
    let n = (b.h / lh) as usize + 2;
    draw::rect(p, b, c.terminal_bg);
    for (k, l) in lines.iter().enumerate().skip(first).take(n) {
        let y = b.y + 4.0 + k as f32 * lh - wb.panel.output_scroll;
        let col = if l.contains("error") || l.contains("Error") || l.contains("Fehler") {
            c.error
        } else if l.starts_with('>') {
            c.accent_soft
        } else {
            c.foreground
        };
        line_text(p, b.x + 12.0, y, lh, b, l, m.code_small, col);
    }
}

fn paint_problems(wb: &mut Workbench, p: &mut Painter<'_>, b: Rect, focused: bool) {
    let c = wb.colors.clone();
    let m = wb.m;
    let fr = Rect::new(b.right() - 300.0, b.y - 32.0, 200.0, 24.0);
    let _ = fr;
    let all = all_problems(wb);
    if all.is_empty() {
        label(
            p,
            Rect::new(b.x + 16.0, b.y + 6.0, b.w, 22.0),
            tr("Im Arbeitsbereich wurden bisher keine Probleme erkannt."),
            m.ui,
            c.foreground_dim,
        );
        return;
    }
    let rh = m.row_h;
    let mut y = b.y - wb.panel.problems_scroll;
    let mut k = 0usize;
    for (path, ds) in &all {
        let rr = Rect::new(b.x, y, b.w, rh);
        let collapsed = wb.panel.collapsed_files.contains(path);
        if rr.bottom() > b.y && rr.y < b.bottom() {
            if k == wb.panel.problems_sel && focused {
                draw::rect(p, rr, c.list_active);
            }
            draw::icon16(
                p,
                Rect::new(rr.x + 6.0, y, 16.0, rh),
                if collapsed {
                    "chevron-right"
                } else {
                    "chevron-down"
                },
                c.foreground_dim,
            );
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (icon, icol) = file_icon(&name);
            draw::icon16(p, Rect::new(rr.x + 24.0, y, 16.0, rh), icon, icol);
            let w = p.measure(&name, m.ui);
            line_text(p, rr.x + 44.0, y, rh, rr, &name, m.ui, c.foreground);
            let dir = path
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            line_text(
                p,
                rr.x + 52.0 + w,
                y,
                rh,
                rr,
                &dir,
                m.ui_small,
                c.foreground_dim,
            );
            let dw = p.measure(&dir, m.ui_small);
            draw::badge(
                p,
                Point::new(rr.x + 66.0 + w + dw + 8.0, y + rh / 2.0),
                ds.len(),
                &c,
            );
        }
        y += rh;
        k += 1;
        if collapsed {
            continue;
        }
        for d in ds {
            let rr = Rect::new(b.x, y, b.w, rh);
            if rr.bottom() > b.y && rr.y < b.bottom() {
                if k == wb.panel.problems_sel && focused {
                    draw::rect(p, rr, c.list_active);
                } else if rr.contains(wb.pointer) {
                    draw::rect(p, rr, c.list_hover);
                }
                let (icon, col) = match d.severity {
                    1 => ("error", c.error),
                    2 => ("warning", c.warning),
                    _ => ("info", c.info),
                };
                draw::icon16(p, Rect::new(rr.x + 30.0, y, 16.0, rh), icon, col);
                let msg = d.message.lines().next().unwrap_or("").to_owned();
                let w = p.measure(&msg, m.ui);
                line_text(p, rr.x + 52.0, y, rh, rr, &msg, m.ui, c.foreground);
                let extra = format!(
                    "{}{} [{}, {}]",
                    d.source,
                    if d.code.is_empty() {
                        String::new()
                    } else {
                        format!("({})", d.code)
                    },
                    d.start.0 + 1,
                    d.start.1 + 1
                );
                line_text(
                    p,
                    rr.x + 60.0 + w,
                    y,
                    rh,
                    rr,
                    &extra,
                    m.ui_small,
                    c.foreground_dim,
                );
            }
            y += rh;
            k += 1;
        }
    }
}

fn paint_console(wb: &mut Workbench, p: &mut Painter<'_>, b: Rect, focused: bool) {
    let c = wb.colors.clone();
    let m = wb.m;
    draw::rect(p, b, c.terminal_bg);
    let lh = m.line_h;
    let input_r = Rect::new(b.x + 8.0, b.bottom() - 28.0, b.w - 16.0, 24.0);
    let area_h = b.h - 32.0;
    let total = wb.panel.console.len() as f32 * lh;
    let scroll = (total - area_h).max(0.0);
    for (k, (kind, text)) in wb.panel.console.iter().enumerate() {
        let y = b.y + 4.0 + k as f32 * lh - scroll;
        if y + lh < b.y || y > input_r.y {
            continue;
        }
        let col = match kind {
            1 => c.error,
            2 => c.accent_soft,
            3 => c.foreground_dim,
            _ => c.foreground,
        };
        line_text(
            p,
            b.x + 12.0,
            y,
            lh,
            Rect::new(b.x, b.y, b.w, area_h),
            text,
            m.code_small,
            col,
        );
    }
    let pl = if wb.debug.session_active() {
        tr("Ausdruck auswerten")
    } else {
        tr("Keine Debugsitzung")
    };
    draw::input(
        p,
        input_r,
        &wb.panel.console_input.text,
        pl,
        Some(wb.panel.console_input.caret),
        None,
        focused,
        &c,
        m.code_small,
    );
}

// --- input -----------------------------------------------------------

pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    pos: Point,
    button: MouseButton,
    clicks: u32,
    mods: Modifiers,
) {
    let _ = mods;
    for (ar, _, cmd) in actions(wb) {
        if ar.contains(pos) {
            wb.run(cx, cmd, None);
            return;
        }
    }
    for (t, r) in tab_rects(wb, None) {
        if r.contains(pos) {
            wb.panel.tab = t;
            return;
        }
    }
    let b = body(wb);
    if !b.contains(pos) {
        return;
    }
    match wb.panel.tab {
        PanelTab::Terminal => {
            let list_w = term_list_w(wb);
            if list_w > 0.0 && pos.x > b.right() - list_w {
                let k = ((pos.y - b.y) / 22.0) as usize;
                if k < wb.panel.terminals.len() {
                    wb.panel.active_term = k;
                    if button == MouseButton::Right {
                        overlay::open_context(
                            wb,
                            pos,
                            vec![
                                (
                                    tr("Terminal beenden").to_owned(),
                                    "workbench.action.terminal.kill".into(),
                                ),
                                (
                                    tr("Terminal leeren").to_owned(),
                                    "workbench.action.terminal.clear".into(),
                                ),
                            ],
                        );
                    }
                }
                return;
            }
            if button == MouseButton::Right
                && wb.settings.str("terminal.integrated.rightClickBehavior") == "default"
            {
                overlay::open_context(
                    wb,
                    pos,
                    vec![
                        (
                            tr("Kopieren").to_owned(),
                            "workbench.action.terminal.copySelection".into(),
                        ),
                        (
                            tr("Einfügen").to_owned(),
                            "workbench.action.terminal.paste".into(),
                        ),
                        (
                            tr("Alles auswählen").to_owned(),
                            "workbench.action.terminal.selectAll".into(),
                        ),
                        (String::new(), String::new()),
                        (
                            tr("Terminal leeren").to_owned(),
                            "workbench.action.terminal.clear".into(),
                        ),
                        (
                            tr("Terminal teilen").to_owned(),
                            "workbench.action.terminal.split".into(),
                        ),
                        (
                            tr("Terminal beenden").to_owned(),
                            "workbench.action.terminal.kill".into(),
                        ),
                    ],
                );
                return;
            }
            if button == MouseButton::Right {
                match wb
                    .settings
                    .str("terminal.integrated.rightClickBehavior")
                    .as_str()
                {
                    "copyPaste" => {
                        if !terminal::copy(wb, cx) {
                            if let Some(t) = cx.clipboard() {
                                terminal::paste(wb, cx, &t);
                            }
                        }
                    }
                    "paste" => {
                        if let Some(t) = cx.clipboard() {
                            terminal::paste(wb, cx, &t);
                        }
                    }
                    _ => {}
                }
                return;
            }
            terminal::sync(wb, cx, false);
            terminal::press(wb, cx, pos, button, clicks);
        }
        PanelTab::Problems => {
            let rh = wb.m.row_h;
            let idx = ((pos.y - b.y + wb.panel.problems_scroll) / rh) as usize;
            wb.panel.problems_sel = idx;
            open_problem(wb, cx, idx, clicks >= 1);
        }
        PanelTab::Output => {
            if button == MouseButton::Right {
                overlay::open_context(
                    wb,
                    pos,
                    vec![
                        (tr("Ausgabe leeren").to_owned(), "output.clear".into()),
                        (tr("Kanal wählen …").to_owned(), "output.pickChannel".into()),
                    ],
                );
            }
        }
        PanelTab::DebugConsole => {}
    }
}

/// Problem row `idx` (files count as rows).
fn open_problem(wb: &mut Workbench, cx: &mut Cx<'_>, idx: usize, open: bool) {
    let all = all_problems(wb);
    let mut k = 0;
    for (path, ds) in all {
        if k == idx {
            if let Some(i) = wb.panel.collapsed_files.iter().position(|p| *p == path) {
                wb.panel.collapsed_files.remove(i);
            } else {
                wb.panel.collapsed_files.push(path);
            }
            return;
        }
        k += 1;
        if wb.panel.collapsed_files.contains(&path) {
            continue;
        }
        for d in ds {
            if k == idx {
                if open && path.is_file() {
                    crate::wb::files::open_path(wb, cx, &path, false, Some(d.start));
                    wb.focus = Focus::Editor;
                }
                return;
            }
            k += 1;
        }
    }
}

pub fn drag(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    if wb.panel.tab == PanelTab::Terminal {
        terminal::drag(wb, cx, pos);
    }
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton) {
    if wb.panel.tab == PanelTab::Terminal {
        terminal::release(wb, cx, pos, button);
    }
}

/// `dy` moves the view up; the terminal takes the wheel as Komet does.
pub fn scroll(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    pos: Point,
    dy: f32,
    delta: orbit_kit::event::ScrollDelta,
) {
    match wb.panel.tab {
        PanelTab::Terminal => {
            if terminal::view_rect(wb).is_some_and(|r| r.contains(pos)) {
                terminal::wheel(wb, cx, pos, delta);
            }
        }
        PanelTab::Output => {
            wb.panel.output_scroll = (wb.panel.output_scroll - dy).max(0.0);
            wb.panel.output_follow = false;
        }
        PanelTab::Problems => wb.panel.problems_scroll = (wb.panel.problems_scroll - dy).max(0.0),
        PanelTab::DebugConsole => wb.panel.console_scroll = (wb.panel.console_scroll - dy).max(0.0),
    }
}

pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    match wb.panel.tab {
        PanelTab::Terminal => {
            if wb.panel.terminals.is_empty() {
                return false;
            }
            terminal::key(wb, cx, k)
        }
        PanelTab::Problems => {
            match k.keysym {
                Keysym::UP => wb.panel.problems_sel = wb.panel.problems_sel.saturating_sub(1),
                Keysym::DOWN => wb.panel.problems_sel += 1,
                s if s.is_enter() => {
                    let i = wb.panel.problems_sel;
                    open_problem(wb, cx, i, true);
                }
                _ => return false,
            }
            true
        }
        PanelTab::DebugConsole => {
            match wb.panel.console_input.key(cx, k) {
                Outcome::Submit => {
                    let expr = std::mem::take(&mut wb.panel.console_input.text);
                    wb.panel.console_input.caret = 0;
                    wb.panel.console_input.anchor = 0;
                    wb.panel.console.push((2, format!("> {expr}")));
                    crate::wb::lsp_ui::evaluate(wb, &expr);
                }
                Outcome::Ignored => return false,
                _ => {}
            }
            true
        }
        PanelTab::Output => {
            if k.keysym == Keysym::END {
                wb.panel.output_follow = true;
                return true;
            }
            false
        }
    }
}

/// Open a new terminal; `command` runs instead of the shell.
pub fn new_terminal(
    wb: &mut Workbench,
    cwd: Option<PathBuf>,
    command: Option<&str>,
    task: Option<String>,
    env: &[(String, String)],
) -> Option<u64> {
    let id = wb.panel.next_term;
    wb.panel.next_term += 1;
    let cwd = cwd.or_else(|| {
        let s = wb.settings.str("terminal.integrated.cwd");
        if s.is_empty() {
            wb.folder().map(std::path::Path::to_path_buf)
        } else {
            Some(PathBuf::from(s))
        }
    });
    // A program that cannot start shows why in the terminal itself.
    let mut t = terminal::spawn(wb, id, cwd, command, env);
    t.task = task;
    terminal::watch(wb, &t);
    wb.panel.terminals.push(t);
    wb.panel.active_term = wb.panel.terminals.len() - 1;
    wb.panel.tab = PanelTab::Terminal;
    wb.panel.visible = true;
    wb.focus = Focus::Panel;
    Some(id)
}
