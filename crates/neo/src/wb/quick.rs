// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The quick input at the top of the window: command palette (`>`), go to
//! file, go to line (`:`), symbols (`@`, `#`), help (`?`) and every pick
//! list and prompt of the workbench.

use std::path::PathBuf;

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::Cx;

use crate::commands::{self, COMMANDS};
use crate::icons::file_icon;
use crate::text::buffer::Sel;
use crate::wb::draw::{self, line_text};
use crate::wb::editor::fuzzy;
use crate::wb::field::{LineInput, Outcome};
use crate::wb::{Focus, Workbench};

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub label: String,
    pub description: String,
    pub detail: String,
    pub icon: Option<(&'static str, orbit_kit::theme::Rgba)>,
    pub key: String,
    /// Command to run when picked; `|arg` appended.
    pub cmd: String,
    pub separator: Option<String>,
    pub matches: Vec<usize>,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// Decided by the prefix of the input.
    Auto,
    /// A fixed list; the input filters it.
    List,
    /// Free text; enter runs `cmd|text`.
    Input { cmd: String },
}

pub struct Quick {
    pub mode: Mode,
    pub title: String,
    pub placeholder: String,
    pub input: LineInput,
    pub all: Vec<Item>,
    pub items: Vec<Item>,
    pub selected: usize,
    pub scroll: usize,
    /// For go to line: where the caret was, restored on escape.
    pub restore: Option<(Vec<Sel>, f32)>,
    pub prefix: String,
    pub message: String,
    pub busy: bool,
}

impl Quick {
    fn new(mode: Mode, text: &str) -> Self {
        Quick {
            mode,
            title: String::new(),
            placeholder: String::new(),
            input: LineInput::new(text),
            all: Vec::new(),
            items: Vec::new(),
            selected: 0,
            scroll: 0,
            restore: None,
            prefix: String::new(),
            message: String::new(),
            busy: false,
        }
    }
}

const ROW_H: f32 = 24.0;
const MAX_ROWS: usize = 14;

pub fn open(wb: &mut Workbench, text: &str) {
    let mut q = Quick::new(Mode::Auto, text);
    q.input.caret = q.input.text.len();
    q.input.anchor = q.input.caret;
    // Remember the caret for go to line.
    if let Some((v, _)) = wb.active_text() {
        q.restore = Some((v.sels.clone(), v.scroll_y));
    }
    wb.quick = Some(q);
    wb.context = None;
    if text.is_empty() || !text.starts_with(['>', ':', '@', '#', '?', '%']) {
        load_files(wb);
    }
    refresh(wb);
}

/// A pick list; items carry their commands.
pub fn pick(wb: &mut Workbench, title: &str, placeholder: &str, items: Vec<Item>) {
    let mut q = Quick::new(Mode::List, "");
    q.title = title.to_owned();
    q.placeholder = placeholder.to_owned();
    q.selected = items.iter().position(|i| i.checked).unwrap_or(0);
    q.all = items;
    wb.quick = Some(q);
    refresh(wb);
    if let Some(q) = wb.quick.as_mut() {
        q.selected = q.items.iter().position(|i| i.checked).unwrap_or(0);
        ensure(q);
    }
}

/// A text prompt; enter runs `cmd|text`.
pub fn prompt(wb: &mut Workbench, title: &str, placeholder: &str, value: &str, cmd: &str) {
    let mut q = Quick::new(
        Mode::Input {
            cmd: cmd.to_owned(),
        },
        value,
    );
    q.input.select_all();
    q.title = title.to_owned();
    q.placeholder = placeholder.to_owned();
    wb.quick = Some(q);
}

fn load_files(wb: &mut Workbench) {
    if wb.folders.is_empty() {
        return;
    }
    wb.quick_gen += 1;
    if let Some(b) = &wb.bridge {
        crate::services::search::spawn_files(
            b.tx.clone(),
            wb.quick_gen,
            wb.folders.clone(),
            wb.settings.globs("files.exclude"),
        );
    }
}

pub fn on_files(wb: &mut Workbench, generation: u64, files: Vec<PathBuf>) {
    if generation != wb.quick_gen {
        return;
    }
    wb.quick_files = files;
    if wb.quick.as_ref().is_some_and(|q| q.mode == Mode::Auto) {
        refresh(wb);
    }
}

fn rel(wb: &Workbench, p: &std::path::Path) -> String {
    wb.folders
        .iter()
        .find_map(|f| p.strip_prefix(f).ok())
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// Rebuild the shown items from the input.
pub fn refresh(wb: &mut Workbench) {
    let Some(q) = wb.quick.as_ref() else {
        return;
    };
    let text = q.input.text.clone();
    let mode = q.mode.clone();
    let items = match mode {
        Mode::List => {
            let all = q.all.clone();
            filter(all, &text)
        }
        Mode::Input { .. } => Vec::new(),
        Mode::Auto => {
            if let Some(rest) = text.strip_prefix('>') {
                command_items(wb, rest.trim())
            } else if let Some(rest) = text.strip_prefix(':') {
                goto_line_preview(wb, rest.trim());
                Vec::new()
            } else if let Some(rest) = text.strip_prefix('@') {
                let doc = wb.active_doc_id();
                let syms = doc
                    .map(|d| crate::wb::lsp_ui::symbol_items(wb, d))
                    .unwrap_or_default();
                let rest = rest.trim_start_matches(':');
                filter(syms, rest)
            } else if let Some(rest) = text.strip_prefix('#') {
                crate::wb::lsp_ui::workspace_symbols(wb, rest.trim());
                let all = wb.quick.as_ref().map(|q| q.all.clone()).unwrap_or_default();
                filter(all, rest.trim())
            } else if let Some(rest) = text.strip_prefix('%') {
                // Quick search in files, like VS Code's quick text search.
                crate::wb::search::quick_text(wb, rest.trim())
            } else if text.starts_with('?') {
                help_items()
            } else {
                file_items(wb, &text)
            }
        }
    };
    if let Some(q) = wb.quick.as_mut() {
        q.items = items;
        q.selected = q.selected.min(q.items.len().saturating_sub(1));
        if !matches!(q.mode, Mode::List) {
            q.selected = 0;
        }
        q.scroll = 0;
        ensure(q);
    }
}

fn filter(all: Vec<Item>, text: &str) -> Vec<Item> {
    if text.is_empty() {
        return all;
    }
    let mut scored: Vec<(i64, Item)> = all
        .into_iter()
        .filter(|i| i.separator.is_none() || true)
        .filter_map(|mut i| {
            let (s, pos) = fuzzy(text, &i.label).or_else(|| {
                fuzzy(text, &format!("{} {}", i.label, i.description))
                    .map(|(s, _)| (s - 10, Vec::new()))
            })?;
            i.matches = pos;
            i.separator = None;
            Some((s, i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, i)| i).collect()
}

fn command_items(wb: &Workbench, text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let history = wb.state.command_history.clone();
    let make = |c: &commands::Command| Item {
        label: commands::label(c),
        description: String::new(),
        detail: if orbit_i18n::language() == orbit_i18n::Language::English {
            String::new()
        } else {
            c.id.to_owned()
        },
        icon: None,
        key: wb
            .keymap
            .key_for(c.id)
            .map(|k| k.display())
            .unwrap_or_default(),
        cmd: c.id.to_owned(),
        separator: None,
        matches: Vec::new(),
        checked: false,
    };
    if text.is_empty() {
        let mut first = true;
        for id in &history {
            if let Some(c) = commands::find(id) {
                let mut it = make(c);
                if first {
                    it.separator = Some(tr("zuletzt verwendet").to_owned());
                    first = false;
                }
                items.push(it);
            }
        }
        let mut first = true;
        let mut rest: Vec<Item> = COMMANDS
            .iter()
            .filter(|c| !history.iter().any(|h| h == c.id))
            .filter(|c| c.scope == commands::Scope::Global || c.scope == commands::Scope::Editor)
            .map(make)
            .collect();
        rest.sort_by(|a, b| a.label.cmp(&b.label));
        let had_history = !items.is_empty();
        for mut it in rest {
            if first && had_history {
                it.separator = Some(tr("andere Befehle").to_owned());
            }
            first = false;
            items.push(it);
        }
        return items;
    }
    let all: Vec<Item> = COMMANDS.iter().map(make).collect();
    let mut scored: Vec<(i64, Item)> = all
        .into_iter()
        .filter_map(|mut i| {
            let hit = fuzzy(text, &i.label)
                .or_else(|| fuzzy(text, &i.cmd).map(|(s, _)| (s - 15, Vec::new())))?;
            i.matches = hit.1;
            let bonus = if history.iter().any(|h| *h == i.cmd) {
                15
            } else {
                0
            };
            Some((hit.0 + bonus, i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, i)| i).take(300).collect()
}

fn file_items(wb: &Workbench, text: &str) -> Vec<Item> {
    let query: String = text.split(':').next().unwrap_or("").replace(' ', "");
    let mut out = Vec::new();
    let make = |p: &PathBuf, matches: Vec<usize>| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = p.parent().map(|d| rel(wb, d)).unwrap_or_default();
        Item {
            icon: Some(file_icon(&name)),
            label: name,
            description: dir,
            detail: String::new(),
            key: String::new(),
            cmd: format!(
                "quickopen.open|{}{}",
                p.display(),
                text.find(':').map(|i| &text[i..]).unwrap_or("")
            ),
            separator: None,
            matches,
            checked: false,
        }
    };
    // Open and recent files first.
    let mut seen = std::collections::HashSet::new();
    let mut recent: Vec<PathBuf> = Vec::new();
    for d in wb.docs.values() {
        if let Some(p) = &d.doc.path {
            recent.push(p.clone());
        }
    }
    recent.extend(wb.state.recent_files.iter().cloned());
    if query.is_empty() {
        let mut first = true;
        for p in recent {
            if seen.insert(p.clone()) && p.is_file() {
                let mut it = make(&p, Vec::new());
                if first {
                    it.separator = Some(tr("zuletzt geöffnet").to_owned());
                    first = false;
                }
                out.push(it);
            }
            if out.len() > 30 {
                break;
            }
        }
        if wb.folders.is_empty() && out.is_empty() {
            let mut it = Item {
                label: tr("Ordner öffnen …").to_owned(),
                cmd: "workbench.action.files.openFolder".into(),
                ..Item::default()
            };
            it.icon = Some(("folder", wb.colors.folder));
            out.push(it);
        }
        return out;
    }
    let mut scored: Vec<(i64, PathBuf, Vec<usize>)> = Vec::new();
    for p in recent.iter().chain(wb.quick_files.iter()) {
        if !seen.insert(p.clone()) {
            continue;
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some((s, pos)) = fuzzy(&query, &name) {
            scored.push((s + 30, p.clone(), pos));
        } else if let Some((s, _)) = fuzzy(&query, &rel(wb, p)) {
            scored.push((s, p.clone(), Vec::new()));
        }
    }
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.as_os_str().len().cmp(&b.1.as_os_str().len()))
    });
    for (_, p, pos) in scored.into_iter().take(200) {
        out.push(make(&p, pos));
    }
    // Commands matching too, like VS Code shows nothing else: keep files.
    out
}

fn help_items() -> Vec<Item> {
    let rows = [
        ("", tr("Gehe zu Datei")),
        (">", tr("Befehle anzeigen und ausführen")),
        (":", tr("Gehe zu Zeile/Spalte")),
        ("@", tr("Gehe zu Symbol im Editor")),
        ("#", tr("Gehe zu Symbol im Arbeitsbereich")),
        ("%", tr("Schnellsuche in Dateien")),
        ("?", tr("Hilfe")),
    ];
    rows.iter()
        .map(|(p, t)| Item {
            label: if p.is_empty() {
                "…".to_owned()
            } else {
                (*p).to_owned()
            },
            description: (*t).to_owned(),
            cmd: format!("quick.prefix|{p}"),
            ..Item::default()
        })
        .collect()
}

/// Jump while typing `:line:col`, so the target is visible.
fn goto_line_preview(wb: &mut Workbench, text: &str) {
    let mut parts = text.split([':', ',']);
    let line = parts.next().and_then(|s| s.trim().parse::<isize>().ok());
    let col = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
    let lines = wb
        .active_text()
        .map(|(_, d)| d.doc.len_lines())
        .unwrap_or(0);
    if let Some(q) = wb.quick.as_mut() {
        q.message = match line {
            Some(_) => tr!(
                "Zeile {l}, Spalte {c} aufrufen.",
                l = line.unwrap_or(1),
                c = col.unwrap_or(1)
            ),
            None => tr!(
                "Aktuelle Zeile: {l}. Zeilennummer zwischen 1 und {n} eingeben.",
                l = 1,
                n = lines
            ),
        };
    }
    let Some(line) = line else {
        return;
    };
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let n = d.doc.len_lines() as isize;
    let l = if line < 0 {
        (n + line).max(0)
    } else {
        (line - 1).clamp(0, n - 1)
    } as usize;
    let c = col.unwrap_or(1).saturating_sub(1);
    let pos = d.doc.lc_to_pos(l, c);
    v.sels = vec![Sel::caret(pos)];
    v.primary = 0;
    v.reveal_center = true;
    v.reveal(&d.doc, 0);
}

fn ensure(q: &mut Quick) {
    if q.selected < q.scroll {
        q.scroll = q.selected;
    } else if q.selected >= q.scroll + MAX_ROWS {
        q.scroll = q.selected + 1 - MAX_ROWS;
    }
}

fn accept(wb: &mut Workbench, cx: &mut Cx<'_>, aside: bool) {
    let Some(q) = wb.quick.take() else {
        return;
    };
    match &q.mode {
        Mode::Input { cmd } => {
            let arg = serde_json::Value::from(q.input.text.clone());
            wb.focus = Focus::Editor;
            wb.run(cx, &cmd.clone(), Some(arg));
        }
        _ => {
            if q.input.text.starts_with(':') {
                // The preview already moved the caret.
                if let Some((v, d)) = wb.active_text() {
                    v.reveal_center = true;
                    v.reveal(&d.doc, 0);
                }
                wb.focus = Focus::Editor;
                return;
            }
            let Some(item) = q.items.get(q.selected).cloned() else {
                return;
            };
            if item.cmd.starts_with("quick.prefix|") {
                let p = item.cmd.trim_start_matches("quick.prefix|").to_owned();
                open(wb, &p);
                return;
            }
            if let Some(cmd) = item.cmd.strip_prefix(">") {
                let _ = cmd;
            }
            // Remember commands for "recently used".
            if q.input.text.starts_with('>') && !item.cmd.contains('|') {
                wb.state.command_history.retain(|c| *c != item.cmd);
                wb.state.command_history.insert(0, item.cmd.clone());
                wb.state.command_history.truncate(30);
            }
            let (id, arg) = match item.cmd.split_once('|') {
                Some((i, a)) => (i.to_owned(), Some(serde_json::Value::from(a))),
                None => (item.cmd.clone(), None),
            };
            if id.is_empty() {
                return;
            }
            if aside && id == "quickopen.open" {
                wb.run(cx, "workbench.action.splitEditor", None);
            }
            if id == "quickopen.open" || id.starts_with("workbench.action") {
                wb.focus = Focus::Editor;
            }
            wb.run(cx, &id, arg);
        }
    }
}

fn cancel(wb: &mut Workbench) {
    if let Some(q) = wb.quick.take() {
        if q.input.text.starts_with(':') || q.input.text.starts_with('@') {
            if let (Some((sels, scroll)), Some((v, _))) = (q.restore, wb.active_text()) {
                v.sels = sels;
                v.scroll_y = scroll;
            }
        }
    }
}

pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(q) = wb.quick.as_mut() else {
        return false;
    };
    let n = q.items.len();
    match k.keysym {
        Keysym::UP => {
            q.selected = if q.selected == 0 {
                n.saturating_sub(1)
            } else {
                q.selected - 1
            };
            ensure(q);
            preview_symbol(wb);
            return true;
        }
        Keysym::DOWN => {
            q.selected = if n == 0 { 0 } else { (q.selected + 1) % n };
            ensure(q);
            preview_symbol(wb);
            return true;
        }
        Keysym::PAGE_UP => {
            q.selected = q.selected.saturating_sub(MAX_ROWS);
            ensure(q);
            return true;
        }
        Keysym::PAGE_DOWN => {
            q.selected = (q.selected + MAX_ROWS).min(n.saturating_sub(1));
            ensure(q);
            return true;
        }
        _ => {}
    }
    // Ctrl+P again / Ctrl+Shift+P cycle like VS Code.
    if k.mods.ctrl && k.keysym.letter() == Some('p') && !k.mods.shift {
        q.selected = if n == 0 { 0 } else { (q.selected + 1) % n };
        ensure(q);
        return true;
    }
    match q.input.key(cx, k) {
        Outcome::Submit => {
            accept(wb, cx, k.mods.ctrl);
            true
        }
        Outcome::Cancel => {
            cancel(wb);
            true
        }
        Outcome::Changed => {
            refresh(wb);
            true
        }
        Outcome::Moved => true,
        Outcome::Ignored => {
            // Unknown keys close the quick input and go on as usual.
            if k.mods.ctrl || k.mods.alt {
                cancel(wb);
                return false;
            }
            true
        }
    }
}

fn preview_symbol(wb: &mut Workbench) {
    let Some(q) = wb.quick.as_ref() else {
        return;
    };
    if !q.input.text.starts_with('@') {
        return;
    }
    let Some(item) = q.items.get(q.selected) else {
        return;
    };
    if let Some(line) = item
        .cmd
        .strip_prefix("editor.gotoLine|")
        .and_then(|l| l.parse::<usize>().ok())
    {
        if let Some((v, d)) = wb.active_text() {
            let pos = d.doc.line_start(line);
            v.sels = vec![Sel::caret(pos)];
            v.reveal_center = true;
            v.reveal(&d.doc, 0);
        }
    }
}

pub fn frame(wb: &Workbench) -> Rect {
    let r = wb.rect;
    let w = 600.0f32.min(r.w - 40.0);
    let q = wb.quick.as_ref();
    let rows = q.map_or(0, |q| q.items.len().min(MAX_ROWS)) as f32;
    let extra = q.map_or(0.0, |q| if q.title.is_empty() { 0.0 } else { 26.0 } + if q.message.is_empty() { 0.0 } else { 26.0 });
    let h = 44.0 + extra + rows * ROW_H + if rows > 0.0 { 6.0 } else { 0.0 };
    Rect::new(r.x + (r.w - w) / 2.0, r.y + 8.0, w, h)
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>) {
    let fr = frame(wb);
    let c = wb.colors.clone();
    let m = wb.m;
    let Some(q) = wb.quick.as_ref() else {
        return;
    };
    p.shadow(fr, 10.0);
    draw::round(p, fr, 10.0, c.quick_input_bg);
    draw::outline(p, fr, 10.0, c.border);
    draw::rect(
        p,
        Rect::new(fr.x + 10.0, fr.y, fr.w - 20.0, 1.0),
        c.accent.with_alpha(0x70),
    );
    let mut y = fr.y + 6.0;
    if !q.title.is_empty() {
        draw::label_center(
            p,
            Rect::new(fr.x, y, fr.w, 22.0),
            &q.title,
            m.title,
            c.foreground,
        );
        y += 26.0;
    }
    let input = Rect::new(fr.x + 6.0, y, fr.w - 12.0, 30.0);
    draw::input(
        p,
        input,
        &q.input.text,
        &q.placeholder,
        Some(q.input.caret),
        Some(q.input.selection()),
        true,
        &c,
        m.ui,
    );
    y += 38.0;
    if !q.message.is_empty() {
        draw::label(
            p,
            Rect::new(fr.x + 12.0, y - 4.0, fr.w - 24.0, 24.0),
            &q.message,
            m.ui,
            c.foreground_dim,
        );
        y += 26.0;
    }
    if q.items.is_empty()
        && q.input.text.len() > 1
        && matches!(q.mode, Mode::Auto)
        && !q.input.text.starts_with(':')
        && !q.input.text.starts_with('?')
    {
        let none = if q.input.text.starts_with('>') {
            tr("Keine passenden Befehle")
        } else {
            tr("Keine passenden Ergebnisse")
        };
        draw::label(
            p,
            Rect::new(fr.x + 12.0, y, fr.w - 24.0, ROW_H),
            none,
            m.ui,
            c.foreground_dim,
        );
        return;
    }
    let end = (q.scroll + MAX_ROWS).min(q.items.len());
    for i in q.scroll..end {
        let it = &q.items[i];
        let r = Rect::new(fr.x + 4.0, y, fr.w - 8.0, ROW_H);
        if i == q.selected {
            draw::glass(p, r, true, true, &c);
        } else if r.contains(wb.pointer) {
            draw::hover_row(p, r, &c);
        }
        if let Some(sep) = &it.separator {
            if i > q.scroll {
                draw::hline(p, r.x, r.y, r.w, c.border);
            }
            draw::label_end(
                p,
                Rect::new(r.right() - 200.0, r.y, 192.0, r.h),
                sep,
                m.ui_small,
                c.foreground_dim,
            );
        }
        let mut x = r.x + 8.0;
        if it.checked {
            draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), "check", c.foreground);
            x += 20.0;
        }
        if let Some((icon, col)) = it.icon {
            draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), icon, col);
            x += 22.0;
        }
        // Label with matched letters highlighted.
        let label_w = p.measure(&it.label, m.ui);
        if !it.matches.is_empty() {
            let mut cx_ = x;
            for (ci, ch) in it.label.chars().enumerate() {
                let s = ch.to_string();
                let w = p.measure(&s, m.ui);
                let col = if it.matches.contains(&ci) {
                    c.accent_soft
                } else {
                    c.foreground
                };
                let font = if it.matches.contains(&ci) {
                    m.ui_bold
                } else {
                    m.ui
                };
                line_text(p, cx_, r.y, r.h, r, &s, font, col);
                cx_ += w;
            }
        } else {
            line_text(
                p,
                x,
                r.y,
                r.h,
                r,
                &it.label,
                m.ui,
                if i == q.selected {
                    c.list_active_fg
                } else {
                    c.foreground
                },
            );
        }
        let after = x + label_w + 10.0;
        let key_w = if it.key.is_empty() {
            0.0
        } else {
            p.measure(&it.key, m.ui_small) + 16.0
        };
        if !it.description.is_empty() {
            let dr = Rect::new(after, r.y, (r.right() - after - key_w - 8.0).max(0.0), r.h);
            draw::label(p, dr, &it.description, m.ui_small, c.foreground_dim);
        }
        if !it.key.is_empty() {
            let kr = Rect::new(r.right() - key_w - 4.0, r.y + 3.0, key_w, r.h - 6.0);
            draw::round(p, kr, 3.0, c.button_secondary.with_alpha(0x90));
            draw::label_center(p, kr, &it.key, m.ui_small, c.foreground);
        }
        y += ROW_H;
    }
    if q.items.len() > MAX_ROWS {
        let list_top = fr.bottom() - 6.0 - MAX_ROWS as f32 * ROW_H;
        let lh = MAX_ROWS as f32 * ROW_H;
        let h = (lh * MAX_ROWS as f32 / q.items.len() as f32).max(16.0);
        let ty = list_top + (lh - h) * q.scroll as f32 / (q.items.len() - MAX_ROWS) as f32;
        draw::rect(p, Rect::new(fr.right() - 8.0, ty, 6.0, h), c.scrollbar);
    }
}

pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, _clicks: u32) -> bool {
    let fr = frame(wb);
    if !fr.contains(pos) {
        cancel(wb);
        return false;
    }
    let Some(q) = wb.quick.as_mut() else {
        return false;
    };
    let top = fr.bottom() - 6.0 - (q.items.len().min(MAX_ROWS)) as f32 * ROW_H;
    if pos.y >= top {
        let i = q.scroll + ((pos.y - top) / ROW_H) as usize;
        if i < q.items.len() {
            q.selected = i;
            accept(wb, cx, false);
        }
    }
    true
}

pub fn drag(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn scroll(wb: &mut Workbench, dy: f32) {
    if let Some(q) = wb.quick.as_mut() {
        let steps = (dy / ROW_H).round() as isize;
        let max = q.items.len().saturating_sub(MAX_ROWS) as isize;
        q.scroll = (q.scroll as isize - steps).clamp(0, max) as usize;
    }
}
