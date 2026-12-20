// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The integrated terminal: Orbit's terminal core (orbit-term) drawn in
//! the panel with Moritz Code.

use std::cell::Cell;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::rc::Rc;

use orbit_kit::event::KeyEvent;
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::theme::Rgba;
use orbit_kit::Cx;
use orbit_term::{
    Config, Flags, PtyCommand, RenderCell, Rgb, Scheme, SelectionKind, Session, Size,
};

use crate::colors::{Colors, ANSI};
use crate::wb::draw;
use crate::wb::Workbench;

pub struct TermView {
    pub id: u64,
    pub session: Option<Session>,
    pub title: String,
    pub cwd: Option<PathBuf>,
    pub exited: Option<String>,
    /// Size in cells last sent to the pty.
    pub size: (usize, usize),
    /// Set for tasks: the label shown in the list.
    pub task: Option<String>,
    pub selecting: bool,
    pub cells: Vec<RenderCellOwned>,
    pub rect: Rect,
}

/// A cell copied out of the terminal for drawing.
#[derive(Debug, Clone)]
pub struct RenderCellOwned {
    pub col: usize,
    pub text: String,
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub wide: bool,
}

fn rgb(c: Rgba) -> Rgb {
    Rgb::new(c.r, c.g, c.b)
}

fn rgba(c: Rgb) -> Rgba {
    Rgba::rgb(c.r, c.g, c.b)
}

pub fn scheme(c: &Colors) -> Scheme {
    let mut s = Scheme::pinkstar();
    for (i, v) in ANSI.iter().enumerate() {
        s.ansi[i] = Rgb::new((v >> 16) as u8, (v >> 8) as u8, *v as u8);
    }
    s.foreground = rgb(c.terminal_fg);
    s.background = rgb(c.terminal_bg);
    s.cursor = rgb(c.cursor);
    s.selection_background = rgb(c.selection);
    s.accent = rgb(c.accent);
    s
}

impl TermView {
    /// Start a shell (or `command` through `sh -c`) in `cwd`.
    pub fn spawn(
        wb: &Workbench,
        id: u64,
        cwd: Option<PathBuf>,
        command: Option<&str>,
        env: &[(String, String)],
    ) -> Result<TermView, String> {
        let mut cfg = Config::default();
        cfg.scheme = scheme(&wb.colors);
        cfg.scrollback_lines =
            wb.settings.num("terminal.integrated.scrollback").max(100.0) as usize;
        cfg.cursor_blink = wb.settings.bool("terminal.integrated.cursorBlinking");
        cfg.cursor_shape = match wb.settings.str("terminal.integrated.cursorStyle").as_str() {
            "line" => orbit_term::CursorShape::Bar,
            "underline" => orbit_term::CursorShape::Underline,
            _ => orbit_term::CursorShape::Block,
        };
        let shell = wb.settings.str("terminal.integrated.defaultProfile.linux");
        let mut cmd = match command {
            Some(c) => PtyCommand::program("/bin/sh", &["-c", c]),
            None if !shell.is_empty() => PtyCommand::program(shell.clone(), &[]),
            None => PtyCommand::login_shell(),
        };
        cmd.cwd = cwd.clone().filter(|p| p.is_dir());
        cmd.env
            .push(("TERM_PROGRAM".into(), "MoritzEditNeo".into()));
        cmd.env.push(("COLORTERM".into(), "truecolor".into()));
        if let serde_json::Value::Object(m) = wb.settings.get("terminal.integrated.env.linux") {
            for (k, v) in m {
                if let Some(v) = v.as_str() {
                    cmd.env.push((k.into(), v.into()));
                }
            }
        }
        for (k, v) in env {
            cmd.env.push((k.into(), v.into()));
        }
        let session = Session::spawn(cfg, &cmd, Size::new(80, 24)).map_err(|e| e.to_string())?;
        let title = match command {
            Some(_) => "task".to_owned(),
            None => {
                let s = if shell.is_empty() {
                    orbit_term::pty::user_shell()
                } else {
                    PathBuf::from(shell)
                };
                s.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "sh".into())
            }
        };
        Ok(TermView {
            id,
            session: Some(session),
            title,
            cwd,
            exited: None,
            size: (80, 24),
            task: None,
            selecting: false,
            cells: Vec::new(),
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
        })
    }

    fn fds(&self) -> Option<(OwnedFd, Option<OwnedFd>)> {
        let s = self.session.as_ref()?;
        let pty = s.pty_fd().try_clone_to_owned().ok()?;
        let child = s.child_fd().and_then(|f| f.try_clone_to_owned().ok());
        Some((pty, child))
    }
}

/// Hook the pty of terminal `id` into the event loop.
pub fn watch(wb: &Workbench, t: &TermView) {
    let (Some(b), Some((pty, child))) = (wb.bridge.clone(), t.fds()) else {
        return;
    };
    let id = t.id;
    let (win, me) = (b.win, b.me);
    b.rt(move |rt| {
        let src = Rc::new(Cell::new(None));
        let s2 = src.clone();
        let added = rt.add_fd(pty, move |rt, _| {
            let open = crate::with_rt(rt, win, me, |wb, cx| readable(wb, cx, id)).unwrap_or(false);
            if !open {
                if let Some(s) = s2.take() {
                    rt.remove_source(s);
                }
            }
        });
        if let Ok(s) = added {
            src.set(Some(s));
        }
        if let Some(child) = child {
            let csrc = Rc::new(Cell::new(None));
            let c2 = csrc.clone();
            if let Ok(s) = rt.add_fd(child, move |rt, _| {
                crate::with_rt(rt, win, me, |wb, cx| child_exit(wb, cx, id));
                if let Some(s) = c2.take() {
                    rt.remove_source(s);
                }
            }) {
                csrc.set(Some(s));
            }
        }
    });
}

fn find(wb: &mut Workbench, id: u64) -> Option<&mut TermView> {
    wb.panel.terminals.iter_mut().find(|t| t.id == id)
}

/// Output arrived; returns false once the pty is closed.
fn readable(wb: &mut Workbench, cx: &mut Cx<'_>, id: u64) -> bool {
    let mut events = Vec::new();
    let open = {
        let Some(t) = find(wb, id) else {
            return false;
        };
        let Some(s) = t.session.as_mut() else {
            return false;
        };
        if let Err(e) = s.on_readable() {
            tracing::debug!("pty read: {e}");
        }
        if s.wants_write() {
            let _ = s.on_writable();
        }
        events = s.terminal_mut().take_events();
        let _ = s.terminal_mut().take_damage();
        !s.is_closed()
    };
    for ev in events {
        match ev {
            orbit_term::Event::Title(t) => {
                if let Some(v) = find(wb, id) {
                    if !t.is_empty() {
                        v.title = t;
                    }
                }
            }
            orbit_term::Event::ClipboardStore(_, text) => cx.set_clipboard(text),
            orbit_term::Event::WorkingDirectory(d) => {
                if let Some(v) = find(wb, id) {
                    v.cwd = Some(PathBuf::from(d));
                }
            }
            orbit_term::Event::OpenUrl(u) => crate::wb::editor_input::open_url(&u),
            orbit_term::Event::ChildExited(info) => exited(wb, id, info),
            _ => {}
        }
    }
    if wb.panel.visible && wb.panel.tab == crate::wb::panel::PanelTab::Terminal {
        cx.request_paint();
    }
    open
}

fn child_exit(wb: &mut Workbench, cx: &mut Cx<'_>, id: u64) {
    let info = find(wb, id)
        .and_then(|t| t.session.as_mut())
        .and_then(Session::check_child);
    if let Some(info) = info {
        exited(wb, id, info);
    }
    cx.request_paint();
}

fn exited(wb: &mut Workbench, id: u64, info: orbit_term::ExitInfo) {
    let code = match info {
        orbit_term::ExitInfo::Code(c) => c,
        orbit_term::ExitInfo::Signal(s) => 128 + s,
    };
    let is_task = find(wb, id).is_some_and(|t| t.task.is_some());
    if let Some(t) = find(wb, id) {
        if t.exited.is_none() {
            t.exited = Some(orbit_i18n::tr!(
                "Der Terminalprozess wurde mit dem Exitcode {c} beendet.",
                c = code
            ));
        }
    }
    if is_task {
        crate::wb::lsp_ui::task_finished(wb, id, code);
    } else if code == 0 {
        // A shell that ends closes its terminal, like VS Code.
        close(wb, id);
    }
}

pub fn close(wb: &mut Workbench, id: u64) {
    if let Some(i) = wb.panel.terminals.iter().position(|t| t.id == id) {
        let mut t = wb.panel.terminals.remove(i);
        t.session = None;
        wb.panel.active_term = wb
            .panel
            .active_term
            .min(wb.panel.terminals.len().saturating_sub(1));
    }
}

/// Cell size of the terminal font.
fn cell(wb: &Workbench, p: Option<&mut Painter<'_>>) -> (f32, f32, orbit_kit::text::FontSpec) {
    let size = wb.settings.num("terminal.integrated.fontSize").max(6.0) as f32;
    let font = orbit_kit::text::FontSpec::code(size, 400);
    let lh =
        (size * 1.35 * wb.settings.num("terminal.integrated.lineHeight").max(0.8) as f32).round();
    let cw = match p {
        Some(p) => p.measure("MMMMMMMMMM", font) / 10.0,
        None => size * 0.6,
    };
    (cw.max(1.0), lh, font)
}

pub fn paint(
    wb: &mut Workbench,
    p: &mut Painter<'_>,
    r: Rect,
    index: usize,
    focused: bool,
    caret: bool,
) {
    let (cw, lh, font) = cell(wb, Some(p));
    wb.panel.cell = (cw, lh);
    let c = wb.colors.clone();
    let Some(t) = wb.panel.terminals.get_mut(index) else {
        return;
    };
    t.rect = r;
    draw::rect(p, r, c.terminal_bg);
    let inner = Rect::new(r.x + 10.0, r.y + 4.0, r.w - 24.0, r.h - 8.0);
    let cols = ((inner.w / cw) as usize).max(2);
    let rows = ((inner.h / lh) as usize).max(1);
    let Some(s) = t.session.as_mut() else {
        if let Some(msg) = &t.exited {
            draw::label(
                p,
                Rect::new(inner.x, inner.y, inner.w, lh),
                msg,
                wb.m.ui,
                c.foreground_dim,
            );
        }
        return;
    };
    if (cols, rows) != t.size {
        t.size = (cols, rows);
        let mut sz = Size::new(cols, rows);
        sz.cell_width = cw as u32;
        sz.cell_height = lh as u32;
        let _ = s.resize(sz);
    }
    let term = s.terminal();
    let mut line: Vec<RenderCell<'_>> = Vec::new();
    let bg_default = term.background();
    p.push_clip(inner);
    for row in 0..term.size().rows.min(rows) {
        line.clear();
        term.render_line(row, &mut line);
        let y = inner.y + row as f32 * lh;
        let ty = y + ((lh - font.line_height()) / 2.0).floor();
        // Backgrounds first, then text runs of one style.
        for rc in &line {
            if rc.bg != bg_default || rc.selected {
                let w = if rc.flags.contains(Flags::WIDE) {
                    2.0
                } else {
                    1.0
                };
                draw::rect(
                    p,
                    Rect::new(inner.x + rc.col as f32 * cw, y, cw * w, lh),
                    rgba(rc.bg),
                );
            }
        }
        let mut run = String::new();
        let mut run_col = 0;
        let mut run_fg = Rgb::new(0, 0, 0);
        let mut run_bold = false;
        let flush = |p: &mut Painter<'_>, run: &mut String, col: usize, fg: Rgb, bold: bool| {
            if !run.trim().is_empty() {
                let f = if bold {
                    orbit_kit::text::FontSpec::code(font.size, 700)
                } else {
                    font
                };
                p.text_at(inner.x + col as f32 * cw, ty, inner, run, f, rgba(fg));
            }
            run.clear();
        };
        for rc in &line {
            if rc.flags.contains(Flags::WIDE_SPACER) {
                continue;
            }
            let bold = rc.flags.contains(Flags::BOLD);
            let wide = rc.flags.contains(Flags::WIDE);
            let contiguous = run_col + run.chars().count() == rc.col;
            if run.is_empty() || rc.fg != run_fg || bold != run_bold || !contiguous || wide {
                flush(p, &mut run, run_col, run_fg, run_bold);
                run_col = rc.col;
                run_fg = rc.fg;
                run_bold = bold;
            }
            run.push(rc.ch);
            if let Some(cl) = rc.cluster {
                run.push_str(cl);
            }
            if wide {
                flush(p, &mut run, run_col, run_fg, run_bold);
                run_col = rc.col + 2;
            }
            if rc.flags.contains(Flags::STRIKE) {
                draw::hline(
                    p,
                    inner.x + rc.col as f32 * cw,
                    y + lh / 2.0,
                    cw,
                    rgba(rc.fg),
                );
            }
            if rc.link {
                draw::hline(
                    p,
                    inner.x + rc.col as f32 * cw,
                    y + lh - 2.0,
                    cw,
                    rgba(rc.fg),
                );
            }
        }
        flush(p, &mut run, run_col, run_fg, run_bold);
    }
    if let Some(cur) = term.cursor() {
        let x = inner.x + cur.col as f32 * cw;
        let y = inner.y + cur.row as f32 * lh;
        let w = if cur.wide { cw * 2.0 } else { cw };
        if focused {
            if caret || !cur.blinking {
                match cur.shape {
                    orbit_term::CursorShape::Block => {
                        draw::rect(p, Rect::new(x, y, w, lh), c.cursor.with_alpha(0xC0))
                    }
                    orbit_term::CursorShape::Underline => {
                        draw::rect(p, Rect::new(x, y + lh - 2.0, w, 2.0), c.cursor)
                    }
                    orbit_term::CursorShape::Bar => {
                        draw::rect(p, Rect::new(x, y, 2.0, lh), c.cursor)
                    }
                }
            }
        } else {
            draw::outline(p, Rect::new(x, y, w, lh), 0.0, c.cursor);
        }
    }
    p.pop_clip();
    // Scroll bar of the history.
    let hist = term.history_len();
    if hist > 0 {
        let total = (hist + rows) as f32;
        let h = (r.h * rows as f32 / total).max(16.0);
        let off = term.display_offset() as f32;
        let y = r.y + (r.h - h) * (1.0 - off / hist as f32);
        draw::rect(p, Rect::new(r.right() - 10.0, y, 8.0, h), c.scrollbar);
    }
    if let Some(msg) = &t.exited {
        let y = inner.bottom() - lh;
        draw::rect(p, Rect::new(inner.x, y, inner.w, lh), c.terminal_bg);
        draw::label(
            p,
            Rect::new(inner.x, y, inner.w, lh),
            msg,
            wb.m.ui,
            c.foreground_dim,
        );
    }
}

pub fn active(wb: &mut Workbench) -> Option<&mut TermView> {
    let i = wb.panel.active_term;
    wb.panel.terminals.get_mut(i)
}

/// A key for the program in the terminal.
pub fn key(wb: &mut Workbench, _cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(t) = active(wb) else {
        return false;
    };
    if t.exited.is_some() && t.task.is_some() {
        // Any key closes a finished task terminal.
        let id = t.id;
        close(wb, id);
        return true;
    }
    let Some(s) = t.session.as_mut() else {
        return false;
    };
    let Some(ev) = translate(k) else {
        return false;
    };
    s.terminal_mut().scroll_to_bottom();
    s.terminal_mut().selection_clear();
    let _ = s.key_input(&ev);
    true
}

pub fn paste(wb: &mut Workbench, text: &str) {
    if let Some(s) = active(wb).and_then(|t| t.session.as_mut()) {
        let _ = s.paste(text);
    }
}

pub fn send_text(wb: &mut Workbench, text: &str) {
    if let Some(s) = active(wb).and_then(|t| t.session.as_mut()) {
        let _ = s.write(text.as_bytes());
    }
}

pub fn selection(wb: &mut Workbench) -> Option<String> {
    active(wb)?.session.as_ref()?.terminal().selection_text()
}

fn cell_at(wb: &Workbench, t: &TermView, pos: Point) -> (usize, usize) {
    let (cw, lh) = wb.panel.cell;
    let inner = Rect::new(
        t.rect.x + 10.0,
        t.rect.y + 4.0,
        t.rect.w - 24.0,
        t.rect.h - 8.0,
    );
    let col = ((pos.x - inner.x) / cw.max(1.0)).max(0.0) as usize;
    let row = ((pos.y - inner.y) / lh.max(1.0)).max(0.0) as usize;
    (
        row.min(t.size.1.saturating_sub(1)),
        col.min(t.size.0.saturating_sub(1)),
    )
}

pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, clicks: u32, right: bool) {
    let i = wb.panel.active_term;
    let Some(t) = wb.panel.terminals.get(i) else {
        return;
    };
    let (row, col) = cell_at(wb, t, pos);
    let rcb = wb.settings.str("terminal.integrated.rightClickBehavior");
    let Some(t) = wb.panel.terminals.get_mut(i) else {
        return;
    };
    let Some(s) = t.session.as_mut() else {
        return;
    };
    let term = s.terminal_mut();
    if right {
        match rcb.as_str() {
            "copyPaste" | "default" => {
                if let Some(sel) = term.selection_text() {
                    cx.set_clipboard(sel);
                    term.selection_clear();
                } else if let Some(text) = cx.clipboard() {
                    let _ = s.paste(&text);
                }
            }
            "paste" => {
                if let Some(text) = cx.clipboard() {
                    let _ = s.paste(&text);
                }
            }
            _ => {}
        }
        return;
    }
    if cx.mods().ctrl {
        if term.activate_link(row, col) {
            return;
        }
        if let Some((url, _, _)) = term.url_at(row, col) {
            crate::wb::editor_input::open_url(&url);
            return;
        }
    }
    let kind = match clicks {
        2 => SelectionKind::Word,
        n if n >= 3 => SelectionKind::Line,
        _ => SelectionKind::Simple,
    };
    term.selection_start(row, col, kind);
    t.selecting = true;
}

pub fn drag(wb: &mut Workbench, pos: Point) {
    let i = wb.panel.active_term;
    let Some(t) = wb.panel.terminals.get(i) else {
        return;
    };
    if !t.selecting {
        return;
    }
    let (row, col) = cell_at(wb, t, pos);
    if let Some(s) = wb
        .panel
        .terminals
        .get_mut(i)
        .and_then(|t| t.session.as_mut())
    {
        s.terminal_mut().selection_update(row, col);
    }
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let copy = wb.settings.bool("terminal.integrated.copyOnSelection");
    let Some(t) = active(wb) else {
        return;
    };
    t.selecting = false;
    if let Some(sel) = t
        .session
        .as_ref()
        .and_then(|s| s.terminal().selection_text())
    {
        cx.set_primary(sel.clone());
        if copy {
            cx.set_clipboard(sel);
        }
    }
}

pub fn scroll(wb: &mut Workbench, dy: f32) {
    let lh = wb.panel.cell.1.max(1.0);
    if let Some(s) = active(wb).and_then(|t| t.session.as_mut()) {
        let lines = (dy / lh).round() as isize;
        if lines != 0 {
            s.terminal_mut().scroll_lines(lines);
        }
    }
}

/// A key of the kit as the terminal core wants it (as in Komet).
pub fn translate(key: &KeyEvent) -> Option<orbit_term::KeyEvent> {
    use orbit_term::{Key, KeyAction, Modifiers};
    let text = key.text.clone().unwrap_or_default();
    let k = match Key::from_keysym(key.keysym.0) {
        Some(k) => k,
        None => Key::Char(text.chars().next()?),
    };
    Some(orbit_term::KeyEvent {
        key: k,
        mods: Modifiers {
            shift: key.mods.shift,
            alt: key.mods.alt,
            ctrl: key.mods.ctrl,
            super_: key.mods.logo,
            ..Modifiers::default()
        },
        text,
        action: if key.pressed {
            KeyAction::Press
        } else {
            KeyAction::Release
        },
        shifted: None,
        base_layout: None,
    })
}
