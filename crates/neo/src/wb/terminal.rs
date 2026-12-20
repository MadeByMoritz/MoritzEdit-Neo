// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The integrated terminal is Komet, the terminal of PinkStarOS: its view
//! draws the cells, its file `~/.config/pinkstaros/komet.toml` sets font,
//! colours, cursor and history, and its shell integration gives the
//! PinkStarOS prompt. The workbench only places the view in the panel and
//! hands it the input that is not a workbench binding.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use komet::config::Config as KometConfig;
use komet::font::Fonts;
use komet::keymap::{shortcut, Command};
use komet::view::{TermView as KometView, ViewEvent, ViewSettings};
use orbit_kit::event::{KeyEvent, MouseButton, ScrollDelta};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::wayland::Repeat;
use orbit_kit::widget::{CursorShape, PaintCx, WidgetEvent};
use orbit_kit::Cx;
use orbit_term::{ExitInfo, PtyCommand};

use crate::wb::draw;
use crate::wb::Workbench;

/// Waiting input is retried this often while the program does not read.
const WRITE_RETRY: Duration = Duration::from_millis(10);

pub struct TermView {
    pub id: u64,
    pub view: KometView,
    /// Title the program set (OSC 0/2).
    pub osc_title: String,
    /// Name of the shell or task, when the program set no title.
    pub title: String,
    pub cwd: Option<PathBuf>,
    /// Message of a task that ended.
    pub exited: Option<String>,
    /// Set for tasks: the label shown in the list.
    pub task: Option<String>,
    /// Where the view was last laid out.
    pub rect: Rect,
    write_timer: bool,
}

impl TermView {
    pub fn label(&self) -> String {
        if let Some(t) = &self.task {
            return t.clone();
        }
        if self.osc_title.is_empty() {
            self.title.clone()
        } else {
            self.osc_title.clone()
        }
    }
}

/// Komet's settings as the file has them now; changes apply to the next
/// terminal, as in Komet.
fn komet_config() -> KometConfig {
    match komet::config::default_path() {
        Some(p) => KometConfig::load(&p).0,
        None => KometConfig::default(),
    }
}

fn view_settings(cfg: &KometConfig) -> ViewSettings {
    ViewSettings {
        font_size: cfg.font.size,
        // The panel is never see-through.
        opacity: 255,
        scrollbar: cfg.window.scrollbar,
        visual_bell: cfg.bell.visual,
    }
}

/// The shell with Komet's prompt, or the shell the user chose for the
/// editor (with the same prompt when Komet has a script for it).
fn shell_command(cfg: &KometConfig, shell: &str) -> PtyCommand {
    let style = cfg.shell.style();
    if shell.is_empty() {
        return komet::shellint::command(style);
    }
    let program = Path::new(shell);
    if let Some(dir) = komet::shellint::script_dir() {
        if komet::shellint::install(&dir).is_ok() {
            let zdotdir = std::env::var_os("ZDOTDIR").filter(|v| !v.is_empty());
            let cmd = komet::shellint::command_with(style, program, &dir, zdotdir);
            if cmd.program.is_some() {
                return cmd;
            }
        }
    }
    PtyCommand::program(program, &[] as &[&str])
}

/// Runs the shell under the process name `komet`, as in Komet itself.
/// Orbit's hook for `su` (`komet-su.bash`, sourced from
/// /etc/bash.bashrc) looks up the process tree for `su` below `komet`
/// and then keeps the PinkStarOS prompt and colours for root and other
/// users; with `mzneo` as parent it would not find Komet. The name comes
/// from a link `komet` to the shell in Komet's private script folder;
/// `$0` stays the shell's own name.
fn as_komet(cmd: &mut PtyCommand) {
    let login = cmd.program.is_none();
    let program = cmd
        .program
        .clone()
        .unwrap_or_else(orbit_term::pty::user_shell);
    let Ok(target) = std::fs::canonicalize(&program) else {
        return;
    };
    let Some(name) = program.file_name().map(|n| n.to_os_string()) else {
        return;
    };
    let Some(base) = komet::shellint::script_dir() else {
        return;
    };
    // One folder per shell, because the link itself must be named komet.
    let dir = base.join("as-komet").join(&name);
    if !ensure_private_dir(&dir) {
        return;
    }
    let link = dir.join("komet");
    if std::fs::read_link(&link).ok().as_deref() != Some(target.as_path()) {
        let tmp = dir.join(".komet.tmp");
        let _ = std::fs::remove_file(&tmp);
        if std::os::unix::fs::symlink(&target, &tmp).is_err()
            || std::fs::rename(&tmp, &link).is_err()
        {
            return;
        }
    }
    let mut argv0 = std::ffi::OsString::new();
    if login {
        argv0.push("-");
    }
    argv0.push(&name);
    cmd.program = Some(link);
    cmd.argv0 = Some(argv0);
}

fn ensure_private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .is_ok()
}

/// Start a shell (or `command` through `sh -c`) in `cwd`.
pub fn spawn(
    wb: &mut Workbench,
    id: u64,
    cwd: Option<PathBuf>,
    command: Option<&str>,
    env: &[(String, String)],
) -> TermView {
    let cfg = komet_config();
    let fonts = wb
        .panel
        .fonts
        .get_or_insert_with(|| Rc::new(RefCell::new(Fonts::new(&cfg.font.family))))
        .clone();
    let shell = wb.settings.str("terminal.integrated.defaultProfile.linux");
    let mut cmd = match command {
        Some(c) => PtyCommand::program("/bin/sh", &["-c", c]),
        None => {
            let mut c = shell_command(&cfg, &shell);
            as_komet(&mut c);
            c
        }
    };
    cmd.cwd = cwd.clone().filter(|p| p.is_dir());
    cmd.env
        .push(("TERM_PROGRAM".into(), "MoritzEditNeo".into()));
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
    let view = KometView::spawn(&cmd, cfg.core(), view_settings(&cfg), fonts);
    let title = match command {
        Some(_) => "task".to_owned(),
        None => {
            let s = cmd
                .argv0
                .clone()
                .map(|a| PathBuf::from(a.to_string_lossy().trim_start_matches('-').to_owned()))
                .or_else(|| cmd.program.clone())
                .unwrap_or_else(orbit_term::pty::user_shell);
            s.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "sh".into())
        }
    };
    TermView {
        id,
        view,
        osc_title: String::new(),
        title,
        cwd,
        exited: None,
        task: None,
        rect: Rect::new(0.0, 0.0, 0.0, 0.0),
        write_timer: false,
    }
}

/// Hook the pty of terminal `id` into the event loop.
pub fn watch(wb: &Workbench, t: &TermView) {
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    let Some(s) = t.view.session() else {
        return;
    };
    let pty = s.pty_fd().try_clone_to_owned().ok();
    let child = s.child_fd().and_then(|f| f.try_clone_to_owned().ok());
    let id = t.id;
    let (win, me) = (b.win, b.me);
    b.rt(move |rt| {
        if let Some(pty) = pty {
            let src = Rc::new(RefCell::new(None));
            let s2 = src.clone();
            let added = rt.add_fd(pty, move |rt, _| {
                let open = crate::with_rt(rt, win, me, |wb, cx| {
                    let open = find(wb, id).is_some_and(|t| t.view.on_readable(cx));
                    drain(wb, cx, id);
                    open
                })
                .unwrap_or(false);
                if !open {
                    // A closed pty stays readable forever.
                    if let Some(s) = s2.borrow_mut().take() {
                        rt.remove_source(s);
                    }
                }
            });
            if let Ok(s) = added {
                *src.borrow_mut() = Some(s);
            }
        }
        if let Some(child) = child {
            let src = Rc::new(RefCell::new(None));
            let s2 = src.clone();
            if let Ok(s) = rt.add_fd(child, move |rt, _| {
                crate::with_rt(rt, win, me, |wb, cx| {
                    if let Some(t) = find(wb, id) {
                        t.view.on_child(cx);
                    }
                    drain(wb, cx, id);
                });
                if let Some(s) = s2.borrow_mut().take() {
                    rt.remove_source(s);
                }
            }) {
                *src.borrow_mut() = Some(s);
            }
        }
    });
}

fn find(wb: &mut Workbench, id: u64) -> Option<&mut TermView> {
    wb.panel.terminals.iter_mut().find(|t| t.id == id)
}

/// Everything the views reported (Komet's views announce it with an
/// action, which ends up here).
pub fn drain_all(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let ids: Vec<u64> = wb.panel.terminals.iter().map(|t| t.id).collect();
    for id in ids {
        drain(wb, cx, id);
    }
}

fn drain(wb: &mut Workbench, cx: &mut Cx<'_>, id: u64) {
    let Some(events) = find(wb, id).map(|t| t.view.take_events()) else {
        return;
    };
    let mut activity = false;
    for ev in events {
        match ev {
            ViewEvent::Title(title) => {
                if let Some(t) = find(wb, id) {
                    t.osc_title = title;
                }
            }
            ViewEvent::Bell => {}
            ViewEvent::Exited { keep } => {
                exited(wb, id, keep);
                if find(wb, id).is_none() {
                    break;
                }
            }
            ViewEvent::OpenUrl(url) => crate::wb::editor_input::open_url(&url),
            ViewEvent::WantsWrite => flush_later(wb, id),
            ViewEvent::Activity => activity = true,
        }
    }
    if activity {
        if let Some(d) = find(wb, id).and_then(|t| t.view.terminal().working_directory()) {
            let d = PathBuf::from(d);
            if let Some(t) = find(wb, id) {
                t.cwd = Some(d);
            }
        }
        ensure_blink(wb);
    }
    if wb.panel.visible && wb.panel.tab == crate::wb::panel::PanelTab::Terminal {
        cx.request_paint();
    }
}

fn exited(wb: &mut Workbench, id: u64, keep: bool) {
    let Some(t) = find(wb, id) else {
        return;
    };
    let info = t.view.exit_info();
    if t.task.is_some() {
        if t.exited.is_some() {
            // Enter after the end of a task closes it.
            close(wb, id);
            return;
        }
        let code = match info {
            Some(ExitInfo::Code(c)) => c,
            Some(ExitInfo::Signal(s)) => 128 + s,
            None => 0,
        };
        t.exited = Some(orbit_i18n::tr!(
            "Der Terminalprozess wurde mit dem Exitcode {c} beendet. Eine Taste schließt das Terminal.",
            c = code
        ));
        crate::wb::lsp_ui::task_finished(wb, id, code);
    } else if !keep {
        // A shell that ends closes its terminal, as in Komet.
        close(wb, id);
        if wb.panel.terminals.is_empty() {
            wb.panel.visible = false;
            wb.focus = crate::wb::Focus::Editor;
        }
    }
}

fn flush_later(wb: &mut Workbench, id: u64) {
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    let Some(t) = find(wb, id) else {
        return;
    };
    if t.write_timer {
        return;
    }
    t.write_timer = true;
    let (win, me) = (b.win, b.me);
    b.rt(move |rt| {
        let _ = rt.add_timer(WRITE_RETRY, move |rt| {
            let again = crate::with_rt(rt, win, me, |wb, _| {
                let Some(t) = find(wb, id) else {
                    return false;
                };
                let again = t.view.on_writable();
                t.write_timer = again;
                again
            })
            .unwrap_or(false);
            if again {
                Repeat::After(WRITE_RETRY)
            } else {
                Repeat::Stop
            }
        });
    });
}

/// Keeps a timer for the blinking cursor of the active terminal.
fn ensure_blink(wb: &mut Workbench) {
    if wb.panel.blink_timer {
        return;
    }
    let now = Instant::now();
    let i = wb.panel.active_term;
    let Some(next) = wb
        .panel
        .terminals
        .get(i)
        .and_then(|t| t.view.next_blink(now))
    else {
        return;
    };
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    wb.panel.blink_timer = true;
    let (win, me) = (b.win, b.me);
    let wait = next.saturating_duration_since(now);
    b.rt(move |rt| {
        let _ = rt.add_timer(wait, move |rt| {
            crate::with_rt(rt, win, me, |wb, cx| {
                wb.panel.blink_timer = false;
                let i = wb.panel.active_term;
                if let Some(t) = wb.panel.terminals.get_mut(i) {
                    t.view.blink_tick(cx);
                }
                ensure_blink(wb);
            });
            Repeat::Stop
        });
    });
}

pub fn close(wb: &mut Workbench, id: u64) {
    if let Some(i) = wb.panel.terminals.iter().position(|t| t.id == id) {
        // Dropping the view ends the session and its program.
        wb.panel.terminals.remove(i);
        wb.panel.active_term = wb
            .panel
            .active_term
            .min(wb.panel.terminals.len().saturating_sub(1));
    }
}

/// The rectangle of the active terminal view in the panel.
pub fn view_rect(wb: &Workbench) -> Option<Rect> {
    if !wb.panel.visible
        || wb.panel.tab != crate::wb::panel::PanelTab::Terminal
        || wb.panel.terminals.is_empty()
    {
        return None;
    }
    let b = crate::wb::panel::body(wb);
    let list_w = crate::wb::panel::term_list_w(wb);
    let r = Rect::new(b.x, b.y, (b.w - list_w).max(0.0), b.h);
    (r.w > 4.0 && r.h > 4.0).then_some(r)
}

/// Lays the active view out where the panel shows it and tells it whether
/// it has the keyboard. Called after every event; `force` after the
/// workbench itself was laid out (window size, zoom).
pub fn sync(wb: &mut Workbench, cx: &mut Cx<'_>, force: bool) {
    let rect = view_rect(wb);
    let focused = rect.is_some() && wb.focus == crate::wb::Focus::Panel && wb.window_active;
    let i = wb.panel.active_term;
    for (k, t) in wb.panel.terminals.iter_mut().enumerate() {
        if k == i {
            if let Some(r) = rect {
                if force || t.rect != r {
                    t.rect = r;
                    orbit_kit::widget::Widget::layout(&mut t.view, cx, r);
                    cx.request_paint();
                }
            }
            t.view.set_focused(cx, focused);
        } else {
            t.view.set_focused(cx, false);
        }
    }
    if focused {
        ensure_blink(wb);
    }
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx, r: Rect, index: usize) {
    let c = wb.colors.clone();
    let ui = wb.m.ui;
    let Some(t) = wb.panel.terminals.get_mut(index) else {
        return;
    };
    if t.rect != r {
        // Laid out at the next event; until then the panel stays plain.
        draw::rect(p, r, c.terminal_bg);
        return;
    }
    let mut vcx = *pcx;
    vcx.rect = r;
    orbit_kit::widget::Widget::paint(&mut t.view, p, &vcx);
    if let Some(msg) = &t.exited {
        let lh = 22.0;
        let bar = Rect::new(r.x, r.bottom() - lh, r.w, lh);
        draw::rect(p, bar, c.panel_bg);
        draw::label(
            p,
            Rect::new(bar.x + 10.0, bar.y, bar.w - 20.0, lh),
            msg,
            ui,
            c.foreground_dim,
        );
    }
}

pub fn active(wb: &mut Workbench) -> Option<&mut TermView> {
    let i = wb.panel.active_term;
    wb.panel.terminals.get_mut(i)
}

/// Pass an event on to the active view.
fn send(wb: &mut Workbench, cx: &mut Cx<'_>, ev: WidgetEvent) -> bool {
    let Some(t) = active(wb) else {
        return false;
    };
    orbit_kit::widget::Widget::event(&mut t.view, cx, ev).handled()
}

/// A key for the terminal: Komet's own shortcuts, then the program.
pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(t) = active(wb) else {
        return false;
    };
    if t.exited.is_some() && t.task.is_some() {
        // Any key closes a finished task terminal.
        let id = t.id;
        close(wb, id);
        return true;
    }
    if let Some(c) = shortcut(k) {
        command(wb, cx, c);
        return true;
    }
    send(wb, cx, WidgetEvent::Key(k.clone()))
}

/// One of Komet's shortcuts, done the workbench's way where it has one.
fn command(wb: &mut Workbench, cx: &mut Cx<'_>, c: Command) {
    let run = |wb: &mut Workbench, cx: &mut Cx<'_>, id: &str| wb.run(cx, id, None);
    match c {
        Command::Copy => run(wb, cx, "workbench.action.terminal.copySelection"),
        Command::Paste => run(wb, cx, "workbench.action.terminal.paste"),
        Command::PastePrimary => {
            if let Some(t) = active(wb) {
                t.view.paste(cx, true);
            }
        }
        Command::SelectAll => run(wb, cx, "workbench.action.terminal.selectAll"),
        Command::Find => run(wb, cx, "workbench.action.terminal.focusFind"),
        Command::NewTab => run(wb, cx, "workbench.action.terminal.new"),
        Command::CloseTab => run(wb, cx, "workbench.action.terminal.kill"),
        Command::NextTab | Command::MoveTabRight => {
            run(wb, cx, "workbench.action.terminal.focusNext");
        }
        Command::PreviousTab | Command::MoveTabLeft => {
            run(wb, cx, "workbench.action.terminal.focusPrevious");
        }
        Command::ZoomIn => zoom(wb, cx, Some(1.0)),
        Command::ZoomOut => zoom(wb, cx, Some(-1.0)),
        Command::ZoomReset => zoom(wb, cx, None),
        Command::Fullscreen => run(wb, cx, "workbench.action.toggleFullScreen"),
        Command::PageUp => scroll_pages(wb, cx, 1),
        Command::PageDown => scroll_pages(wb, cx, -1),
        Command::ScrollTop => scroll_end(wb, cx, true),
        Command::ScrollBottom => scroll_end(wb, cx, false),
        Command::OpenLink | Command::CopyLink | Command::Settings => {
            run(wb, cx, "moritzedit.openKometSettings");
        }
    }
}

/// Font size of all terminals: a step in points, `None` back to the file.
pub fn zoom(wb: &mut Workbench, cx: &mut Cx<'_>, step: Option<f32>) {
    for t in &mut wb.panel.terminals {
        t.view.zoom(cx, step);
        // Laid out again at the next sync.
        t.rect = Rect::new(0.0, 0.0, 0.0, 0.0);
    }
}

pub fn scroll_lines(wb: &mut Workbench, cx: &mut Cx<'_>, lines: isize) {
    if let Some(t) = active(wb) {
        t.view.scroll_lines(cx, lines);
    }
}

pub fn scroll_pages(wb: &mut Workbench, cx: &mut Cx<'_>, pages: isize) {
    if let Some(t) = active(wb) {
        t.view.scroll_pages(cx, pages);
    }
}

pub fn scroll_end(wb: &mut Workbench, cx: &mut Cx<'_>, top: bool) {
    if let Some(t) = active(wb) {
        t.view.scroll_to_end(cx, top);
    }
}

pub fn paste(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    if let Some(t) = active(wb) {
        t.view.paste_text(cx, text);
    }
}

pub fn send_text(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    if let Some(t) = active(wb) {
        t.view.write(cx, text.as_bytes());
    }
}

pub fn copy(wb: &mut Workbench, cx: &mut Cx<'_>) -> bool {
    match active(wb) {
        Some(t) if t.view.has_selection() => {
            t.view.copy(cx);
            true
        }
        _ => false,
    }
}

pub fn select_all(wb: &mut Workbench, cx: &mut Cx<'_>) {
    if let Some(t) = active(wb) {
        t.view.select_all(cx);
    }
}

pub fn find_next(wb: &mut Workbench, cx: &mut Cx<'_>, needle: &str, backwards: bool) -> bool {
    match active(wb) {
        Some(t) => t.view.find(cx, needle, backwards, false),
        None => false,
    }
}

pub fn find_fresh(wb: &mut Workbench, cx: &mut Cx<'_>, needle: &str) -> bool {
    match active(wb) {
        Some(t) => t.view.find_fresh(cx, needle, false),
        None => false,
    }
}

pub fn clear_search(wb: &mut Workbench, cx: &mut Cx<'_>) {
    if let Some(t) = active(wb) {
        t.view.clear_search(cx);
    }
}

/// Press inside the view; the right button belongs to the workbench.
pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton, clicks: u32) {
    let mods = cx.mods();
    send(
        wb,
        cx,
        WidgetEvent::Press {
            pos,
            button,
            clicks,
            mods,
        },
    );
}

pub fn drag(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    send(wb, cx, WidgetEvent::PointerMove(pos));
}

pub fn hover(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    if view_rect(wb).is_some_and(|r| r.contains(pos)) {
        send(wb, cx, WidgetEvent::PointerMove(pos));
    }
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton) {
    let inside = view_rect(wb).is_some_and(|r| r.contains(pos));
    send(
        wb,
        cx,
        WidgetEvent::Release {
            pos,
            button,
            inside,
        },
    );
    if wb.settings.bool("terminal.integrated.copyOnSelection") {
        copy(wb, cx);
    }
}

pub fn wheel(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, delta: ScrollDelta) {
    send(wb, cx, WidgetEvent::Scroll { pos, delta });
}

pub fn animate(wb: &mut Workbench, cx: &mut Cx<'_>, now: Instant) -> bool {
    let i = wb.panel.active_term;
    match wb.panel.terminals.get_mut(i) {
        Some(t) if t.rect.w > 0.0 => orbit_kit::widget::Widget::animate(&mut t.view, cx, now),
        _ => false,
    }
}

pub fn cursor(wb: &Workbench, pos: Point) -> Option<CursorShape> {
    let r = view_rect(wb)?;
    if !r.contains(pos) {
        return None;
    }
    let t = wb.panel.terminals.get(wb.panel.active_term)?;
    Some(orbit_kit::widget::Widget::cursor(&t.view, pos))
}

pub fn ime_cursor(wb: &Workbench) -> Option<Rect> {
    view_rect(wb)?;
    let t = wb.panel.terminals.get(wb.panel.active_term)?;
    orbit_kit::widget::Widget::ime_cursor(&t.view)
}

pub fn ime_commit(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    if let Some(t) = active(wb) {
        t.view.write(cx, text.as_bytes());
    }
}
