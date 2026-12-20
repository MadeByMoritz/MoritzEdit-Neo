// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The two-folder view of MoritzEdit as an editor tab: two folders side by
//! side with the keys of the old terminal program (Tab, Space, Ctrl+K
//! copy, Ctrl+V move, Ctrl+D delete, Ctrl+U rename ...).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, Modifiers, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::services::fsops::{self, Entry, Sort};
use crate::services::Msg;
use crate::wb::draw::{self, label, line_text};
use crate::wb::quick;
use crate::wb::{overlay, Content, Focus, Tab, Workbench};

pub struct Pane {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub cur: usize,
    pub scroll: usize,
    pub marks: HashSet<String>,
    pub error: Option<String>,
    pub sizes: std::collections::HashMap<String, (u64, u64)>,
}

impl Pane {
    fn new(dir: PathBuf) -> Self {
        Pane {
            dir,
            entries: Vec::new(),
            cur: 0,
            scroll: 0,
            marks: HashSet::new(),
            error: None,
            sizes: Default::default(),
        }
    }

    fn load(&mut self, hidden: bool, sort: Sort, select: Option<&str>) {
        match fsops::list_dir(&self.dir, hidden, sort) {
            Ok(e) => {
                self.entries = e;
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.entries.clear();
            }
        }
        if let Some(name) = select {
            if let Some(i) = self.entries.iter().position(|e| e.name == name) {
                self.cur = i;
            }
        }
        self.cur = self.cur.min(self.entries.len().saturating_sub(1));
        self.marks
            .retain(|m| self.entries.iter().any(|e| e.name == *m));
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.cur)
    }

    /// Marked entries, or the current one.
    fn targets(&self) -> Vec<PathBuf> {
        if self.marks.is_empty() {
            self.current()
                .filter(|e| !e.parent)
                .map(|e| vec![self.dir.join(&e.name)])
                .unwrap_or_default()
        } else {
            let mut v: Vec<PathBuf> = self.marks.iter().map(|m| self.dir.join(m)).collect();
            v.sort();
            v
        }
    }
}

pub struct DualPane {
    pub panes: [Pane; 2],
    pub active: usize,
    pub hidden: bool,
    pub sort: Sort,
    pub rect: Rect,
    pub msg: Option<String>,
    pub show_help: bool,
}

impl DualPane {
    pub fn status_line(&self) -> String {
        let p = &self.panes[self.active];
        let marked = p.marks.len();
        let free = fsops::disk_space(&p.dir)
            .map(|(f, t)| {
                tr!(
                    "{f} von {t} frei",
                    f = fsops::human_size(f),
                    t = fsops::human_size(t)
                )
            })
            .unwrap_or_default();
        if marked > 0 {
            tr!("{n} markiert · {free}", n = marked, free = free)
        } else {
            free
        }
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

pub fn open_at(wb: &mut Workbench, cx: &mut Cx<'_>, p: &Path) {
    command(wb, cx, "moritzedit.dualPane.toggle", None);
    if let Some(d) = wb.active_dual() {
        let dir = if p.is_dir() {
            p.to_path_buf()
        } else {
            p.parent().map(Path::to_path_buf).unwrap_or_else(home)
        };
        let a = d.active;
        d.panes[a].dir = dir;
        let (h, s) = (d.hidden, d.sort);
        d.panes[a].load(h, s, p.file_name().and_then(|n| n.to_str()));
    }
}

fn make(wb: &Workbench) -> DualPane {
    let left = wb
        .state
        .dual_left
        .clone()
        .filter(|p| p.is_dir())
        .or_else(|| wb.folder().map(Path::to_path_buf))
        .unwrap_or_else(home);
    let right = wb
        .state
        .dual_right
        .clone()
        .filter(|p| p.is_dir())
        .unwrap_or_else(home);
    let hidden = wb.settings.bool("moritzedit.dualPane.showHidden");
    let sort = Sort::parse(&wb.settings.str("moritzedit.dualPane.sort"));
    let mut d = DualPane {
        panes: [Pane::new(left), Pane::new(right)],
        active: 0,
        hidden,
        sort,
        rect: Rect::new(0.0, 0.0, 0.0, 0.0),
        msg: None,
        show_help: false,
    };
    d.panes[0].load(hidden, sort, None);
    d.panes[1].load(hidden, sort, None);
    d
}

pub fn refresh_all(wb: &mut Workbench) {
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            if let Content::Dual(d) = &mut t.content {
                let (h, s) = (d.hidden, d.sort);
                for p in &mut d.panes {
                    let sel = p.current().map(|e| e.name.clone());
                    p.load(h, s, sel.as_deref());
                }
            }
        }
    }
}

pub fn on_size(wb: &mut Workbench, path: &Path, bytes: u64, files: u64) {
    if let Some(d) = wb.active_dual() {
        for p in &mut d.panes {
            if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) {
                if path.parent() == Some(p.dir.as_path()) {
                    p.sizes.insert(name, (bytes, files));
                }
            }
        }
        d.msg = Some(tr!(
            "{p}: {s} in {n} Dateien",
            p = path.display(),
            s = fsops::human_size(bytes),
            n = fsops::grouped(files)
        ));
    }
}

fn enter(wb: &mut Workbench, cx: &mut Cx<'_>, open_file: bool) {
    let Some(d) = wb.active_dual() else {
        return;
    };
    let a = d.active;
    let (h, s) = (d.hidden, d.sort);
    let Some(e) = d.panes[a].current().cloned() else {
        return;
    };
    if e.parent {
        go_parent(d);
    } else if e.is_dir {
        let p = &mut d.panes[a];
        p.dir = p.dir.join(&e.name);
        p.cur = 0;
        p.scroll = 0;
        p.marks.clear();
        p.load(h, s, None);
    } else if open_file {
        let path = d.panes[a].dir.join(&e.name);
        crate::wb::files::open_path(wb, cx, &path, false, None);
        wb.focus = Focus::Editor;
    }
}

fn go_parent(d: &mut DualPane) {
    let a = d.active;
    let (h, s) = (d.hidden, d.sort);
    let p = &mut d.panes[a];
    let Some(parent) = p.dir.parent().map(Path::to_path_buf) else {
        return;
    };
    let from = p.dir.file_name().map(|n| n.to_string_lossy().into_owned());
    p.dir = parent;
    p.marks.clear();
    p.load(h, s, from.as_deref());
}

pub fn select_all(wb: &mut Workbench) {
    if let Some(d) = wb.active_dual() {
        let a = d.active;
        let names: Vec<String> = d.panes[a]
            .entries
            .iter()
            .filter(|e| !e.parent)
            .map(|e| e.name.clone())
            .collect();
        d.panes[a].marks = names.into_iter().collect();
    }
}

/// Commands of the two-folder view.
pub fn command(wb: &mut Workbench, cx: &mut Cx<'_>, cmd: &str, a: Option<String>) {
    if cmd == "moritzedit.dualPane.toggle" {
        // Show an open one, else open a new tab.
        for gi in 0..wb.groups.len() {
            if let Some(i) = wb.groups[gi]
                .tabs
                .iter()
                .position(|t| matches!(t.content, Content::Dual(_)))
            {
                if wb.active_group == gi && wb.groups[gi].active == i {
                    crate::wb::files::close_tab(wb, cx, gi, i, true);
                } else {
                    wb.active_group = gi;
                    wb.groups[gi].active = i;
                    wb.focus = Focus::Editor;
                }
                return;
            }
        }
        let d = make(wb);
        let id = wb.next_tab;
        wb.next_tab += 1;
        let g = wb.group_mut();
        let at = (g.active + 1).min(g.tabs.len());
        g.tabs.insert(
            at,
            Tab {
                id,
                content: Content::Dual(Box::new(d)),
                preview: false,
                pinned: false,
            },
        );
        g.active = at;
        g.touch();
        wb.focus = Focus::Editor;
        return;
    }
    if cmd == "moritzedit.dualPane.help" {
        if wb.active_dual().is_none() {
            command(wb, cx, "moritzedit.dualPane.toggle", None);
        }
        if let Some(d) = wb.active_dual() {
            d.show_help = !d.show_help;
        }
        return;
    }
    let bridge = wb.bridge.clone();
    let Some(d) = wb.active_dual() else {
        return;
    };
    d.msg = None;
    let a_ = d.active;
    let other = 1 - a_;
    let (h, s) = (d.hidden, d.sort);
    match cmd {
        "moritzedit.dualPane.switchSide" => d.active = other,
        "moritzedit.dualPane.mark" => {
            let p = &mut d.panes[a_];
            if let Some(e) = p.current().filter(|e| !e.parent).map(|e| e.name.clone()) {
                if !p.marks.remove(&e) {
                    p.marks.insert(e);
                }
            }
            p.cur = (p.cur + 1).min(p.entries.len().saturating_sub(1));
        }
        "moritzedit.dualPane.copy" | "moritzedit.dualPane.move" => {
            let items = d.panes[a_].targets();
            let dest = d.panes[other].dir.clone();
            let mv = cmd.ends_with("move");
            if items.is_empty() {
                return;
            }
            d.panes[a_].marks.clear();
            let n = items.len();
            wb.status_message(if mv {
                tr!("{n} Elemente werden verschoben …", n = n)
            } else {
                tr!("{n} Elemente werden kopiert …", n = n)
            });
            crate::wb::files::transfer(wb, items, dest, mv);
        }
        "moritzedit.dualPane.delete" => {
            let items = d.panes[a_].targets();
            if items.is_empty() {
                return;
            }
            wb.explorer.selected = items;
            wb.explorer.focus = usize::MAX;
            crate::wb::files::delete_selected(wb, cx, false);
            if let Some(d) = wb.active_dual() {
                d.panes[a_].marks.clear();
            }
        }
        "moritzedit.dualPane.rename" => {
            if let Some(e) = d.panes[a_].current().filter(|e| !e.parent).cloned() {
                let path = d.panes[a_].dir.join(&e.name);
                wb.dual_target = Some(path);
                quick::prompt(
                    wb,
                    tr("Umbenennen"),
                    tr("Neuer Name"),
                    &e.name,
                    "moritzedit.dualPane.doRename",
                );
            }
        }
        "moritzedit.dualPane.doRename" => {
            let (Some(from), Some(name)) = (wb.dual_target.take(), a) else {
                return;
            };
            if !fsops::valid_name(&name) {
                wb.error(tr!("„{n}“ ist kein gültiger Name.", n = name));
                return;
            }
            let to = from.parent().map(|p| p.join(&name)).unwrap_or_default();
            match std::fs::rename(&from, &to) {
                Ok(()) => {
                    crate::wb::files::path_renamed(wb, &from, &to);
                    refresh_all(wb);
                }
                Err(e) => wb.error(tr!("Umbenennen fehlgeschlagen: {e}", e = e)),
            }
        }
        "moritzedit.dualPane.newFile" | "moritzedit.dualPane.newFolder" => {
            let folder = cmd.ends_with("Folder");
            wb.dual_target = Some(d.panes[a_].dir.clone());
            let next = if folder {
                "moritzedit.dualPane.doNewFolder"
            } else {
                "moritzedit.dualPane.doNewFile"
            };
            quick::prompt(
                wb,
                if folder {
                    tr("Neuer Ordner")
                } else {
                    tr("Neue Datei")
                },
                tr("Name"),
                "",
                next,
            );
        }
        "moritzedit.dualPane.doNewFile" | "moritzedit.dualPane.doNewFolder" => {
            let (Some(dir), Some(name)) = (wb.dual_target.take(), a) else {
                return;
            };
            let p = dir.join(&name);
            let r = if cmd.ends_with("Folder") {
                std::fs::create_dir_all(&p)
            } else {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&p)
                    .map(|_| ())
            };
            match r {
                Ok(()) => {
                    refresh_all(wb);
                    if let Some(d) = wb.active_dual() {
                        let ac = d.active;
                        let (h, s) = (d.hidden, d.sort);
                        d.panes[ac].load(h, s, Some(&name));
                    }
                    if !cmd.ends_with("Folder") {
                        crate::wb::files::open_path(wb, cx, &p, false, None);
                    }
                }
                Err(e) => wb.error(tr!(
                    "„{n}“ konnte nicht erstellt werden: {e}",
                    n = name,
                    e = e
                )),
            }
        }
        "moritzedit.dualPane.search" => {
            wb.dual_target = Some(d.panes[a_].dir.clone());
            quick::prompt(
                wb,
                tr("Dateien suchen"),
                tr("Name oder Teil davon"),
                "",
                "moritzedit.dualPane.doSearch",
            );
        }
        "moritzedit.dualPane.doSearch" => {
            let (Some(dir), Some(q)) = (wb.dual_target.take(), a) else {
                return;
            };
            let ql = q.to_lowercase();
            let mut items = Vec::new();
            let walk = ignore::WalkBuilder::new(&dir)
                .hidden(false)
                .git_ignore(false)
                .build();
            for e in walk.flatten().take(200_000) {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.to_lowercase().contains(&ql) {
                    let p = e.path().to_path_buf();
                    items.push(quick::Item {
                        icon: Some(file_icon(&name)),
                        label: name,
                        description: p
                            .parent()
                            .map(|x| x.display().to_string())
                            .unwrap_or_default(),
                        cmd: format!("moritzedit.dualPane.reveal|{}", p.display()),
                        ..quick::Item::default()
                    });
                    if items.len() >= 500 {
                        break;
                    }
                }
            }
            if items.is_empty() {
                wb.info(tr!("Nichts gefunden für „{q}“.", q = q));
            } else {
                quick::pick(wb, &tr!("Treffer für „{q}“", q = q), "", items);
            }
        }
        "moritzedit.dualPane.reveal" => {
            if let Some(p) = a.map(PathBuf::from) {
                let dir = p.parent().map(Path::to_path_buf).unwrap_or_else(home);
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                d.panes[a_].dir = dir;
                d.panes[a_].load(h, s, name.as_deref());
            }
        }
        "moritzedit.dualPane.goto" => {
            let cur = d.panes[a_].dir.display().to_string();
            quick::prompt(
                wb,
                tr("Gehe zu Pfad"),
                tr("Ordner"),
                &cur,
                "moritzedit.dualPane.doGoto",
            );
        }
        "moritzedit.dualPane.doGoto" => {
            if let Some(p) = a {
                let p = if let Some(rest) = p.strip_prefix('~') {
                    home().join(rest.trim_start_matches('/'))
                } else {
                    PathBuf::from(p)
                };
                if p.is_dir() {
                    d.panes[a_].dir = p;
                    d.panes[a_].load(h, s, None);
                } else if p.is_file() {
                    let dir = p.parent().map(Path::to_path_buf).unwrap_or_else(home);
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                    d.panes[a_].dir = dir;
                    d.panes[a_].load(h, s, name.as_deref());
                } else {
                    wb.error(tr!("„{p}“ gibt es nicht.", p = p.display()));
                }
            }
        }
        "moritzedit.dualPane.chmod" => {
            if let Some(e) = d.panes[a_].current().filter(|e| !e.parent).cloned() {
                wb.dual_target = Some(d.panes[a_].dir.join(&e.name));
                let cur = format!("{:o}", e.mode & 0o7777);
                quick::prompt(
                    wb,
                    &tr!(
                        "Rechte von „{n}“ ({p})",
                        n = e.name,
                        p = fsops::perm_string(e.mode)
                    ),
                    tr("Oktal, zum Beispiel 644 oder 755"),
                    &cur,
                    "moritzedit.dualPane.doChmod",
                );
            }
        }
        "moritzedit.dualPane.doChmod" => {
            let (Some(p), Some(m)) = (wb.dual_target.take(), a) else {
                return;
            };
            match u32::from_str_radix(m.trim(), 8) {
                Ok(mode) if mode <= 0o7777 => {
                    if let Err(e) = fsops::set_mode(&p, mode) {
                        wb.error(tr!("Rechte konnten nicht geändert werden: {e}", e = e));
                    }
                    refresh_all(wb);
                }
                _ => wb.error(tr!("„{m}“ ist keine gültige Oktalzahl.", m = m)),
            }
        }
        "moritzedit.dualPane.size" => {
            if let Some(e) = d.panes[a_]
                .current()
                .filter(|e| e.is_dir && !e.parent)
                .cloned()
            {
                let p = d.panes[a_].dir.join(&e.name);
                d.msg = Some(tr("Größe wird berechnet …").to_owned());
                if let Some(b) = bridge {
                    std::thread::spawn(move || {
                        let (bytes, files) = fsops::tree_size(&p);
                        b.tx.send(Msg::DirSize {
                            path: p,
                            bytes,
                            files,
                        });
                    });
                }
            }
        }
        "moritzedit.dualPane.reload" => {
            for p in &mut d.panes {
                let sel = p.current().map(|e| e.name.clone());
                p.load(h, s, sel.as_deref());
            }
            d.msg = Some(tr("Neu geladen.").to_owned());
        }
        "moritzedit.dualPane.toggleHidden" => {
            d.hidden = !d.hidden;
            let hid = d.hidden;
            for p in &mut d.panes {
                let sel = p.current().map(|e| e.name.clone());
                p.load(hid, s, sel.as_deref());
            }
            d.msg = Some(
                if hid {
                    tr("Versteckte Dateien sichtbar.")
                } else {
                    tr("Versteckte Dateien ausgeblendet.")
                }
                .to_owned(),
            );
            crate::wb::actions::set_setting(
                wb,
                "moritzedit.dualPane.showHidden",
                serde_json::Value::Bool(hid),
            );
        }
        "moritzedit.dualPane.sort" => {
            d.sort = d.sort.next();
            let ns = d.sort;
            for p in &mut d.panes {
                let sel = p.current().map(|e| e.name.clone());
                p.load(h, ns, sel.as_deref());
            }
            d.msg = Some(tr!("Sortiert {s}.", s = ns.label()));
            crate::wb::actions::set_setting(
                wb,
                "moritzedit.dualPane.sort",
                serde_json::Value::from(ns.code()),
            );
        }
        "moritzedit.dualPane.openOpposite" => {
            let p = &d.panes[a_];
            let (target, select) = match p.current() {
                Some(e) if e.parent => (
                    p.dir
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or(p.dir.clone()),
                    None,
                ),
                Some(e) if e.is_dir => (p.dir.join(&e.name), None),
                Some(e) => (p.dir.clone(), Some(e.name.clone())),
                None => (p.dir.clone(), None),
            };
            d.panes[other].dir = target;
            d.panes[other].load(h, s, select.as_deref());
        }
        "moritzedit.dualPane.terminal" => {
            let dir = d.panes[a_].dir.clone();
            crate::wb::panel::new_terminal(wb, Some(dir), None, None, &[]);
        }
        "moritzedit.dualPane.home" => {
            d.panes[a_].dir = home();
            d.panes[a_].load(h, s, None);
        }
        "moritzedit.dualPane.openFolder" => {
            let p = &d.panes[a_];
            let dir = match p.current() {
                Some(e) if e.is_dir && !e.parent => p.dir.join(&e.name),
                _ => p.dir.clone(),
            };
            crate::wb::files::open_folder(wb, cx, dir);
        }
        "moritzedit.dualPane.close" => {
            if d.show_help {
                d.show_help = false;
                return;
            }
            let gi = wb.active_group;
            let ti = wb.groups[gi].active;
            crate::wb::files::close_tab(wb, cx, gi, ti, true);
        }
        _ => {}
    }
}

/// Letters jump to names; arrows, Enter and Backspace move.
pub fn pre_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let m = k.mods;
    if m.ctrl || m.alt {
        return false;
    }
    let Some(d) = wb.active_dual() else {
        return false;
    };
    let a = d.active;
    let n = d.panes[a].entries.len();
    let page = ((d.rect.h - 60.0) / 22.0).max(1.0) as usize;
    match k.keysym {
        Keysym::UP => d.panes[a].cur = d.panes[a].cur.saturating_sub(1),
        Keysym::DOWN => d.panes[a].cur = (d.panes[a].cur + 1).min(n.saturating_sub(1)),
        Keysym::PAGE_UP => d.panes[a].cur = d.panes[a].cur.saturating_sub(page),
        Keysym::PAGE_DOWN => d.panes[a].cur = (d.panes[a].cur + page).min(n.saturating_sub(1)),
        Keysym::HOME => d.panes[a].cur = 0,
        Keysym::END => d.panes[a].cur = n.saturating_sub(1),
        Keysym::BACKSPACE | Keysym::LEFT => go_parent(d),
        Keysym::RIGHT => enter(wb, cx, false),
        s if s.is_enter() => enter(wb, cx, true),
        _ => {
            // "~" is a binding; other printable letters jump.
            let Some(t) = k.text.as_ref().filter(|t| t.chars().count() == 1) else {
                return false;
            };
            let ch = t.chars().next().unwrap_or(' ');
            if !ch.is_alphanumeric() && ch != '.' && ch != '_' {
                return false;
            }
            let lower = ch.to_lowercase().next().unwrap_or(ch);
            let p = &mut d.panes[a];
            let start = p.cur + 1;
            if let Some(i) = (0..n)
                .map(|i| (start + i) % n)
                .find(|i| p.entries[*i].name.to_lowercase().starts_with(lower))
            {
                p.cur = i;
            }
        }
    }
    true
}

pub fn key(_wb: &mut Workbench, _cx: &mut Cx<'_>, _k: &KeyEvent) -> bool {
    false
}

fn pane_rect(d: &DualPane, i: usize) -> Rect {
    let r = d.rect;
    let w = (r.w / 2.0).floor();
    Rect::new(
        r.x + i as f32 * w,
        r.y,
        if i == 0 { w } else { r.w - w },
        r.h,
    )
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let focused = wb.focus == crate::wb::Focus::Editor && gi == wb.active_group;
    let pointer = wb.pointer;
    let Some(Content::Dual(d)) = wb.groups[gi].active_tab_mut().map(|t| &mut t.content) else {
        return;
    };
    d.rect = Rect::new(rect.x, rect.y, rect.w, rect.h - 24.0);
    draw::rect(p, rect, c.editor_bg);
    let rh = 22.0;
    for i in 0..2 {
        let pr = pane_rect(d, i);
        let active = i == d.active;
        let pane = &mut d.panes[i];
        // Header: path.
        let head = Rect::new(pr.x, pr.y, pr.w, 28.0);
        draw::rect(p, head, if active { c.list_inactive } else { c.tab_bar });
        if active {
            draw::rect(
                p,
                Rect::new(head.x, head.bottom() - 2.0, head.w, 2.0),
                if focused {
                    c.accent
                } else {
                    c.foreground_faint
                },
            );
        }
        draw::icon16(
            p,
            Rect::new(head.x + 8.0, head.y, 16.0, head.h),
            "folder-open",
            c.folder,
        );
        label(
            p,
            Rect::new(head.x + 30.0, head.y, head.w - 40.0, head.h),
            &pane.dir.display().to_string(),
            m.ui_bold,
            c.foreground,
        );
        // Column titles.
        let cols = Rect::new(pr.x, head.bottom(), pr.w, 20.0);
        let size_x = pr.right() - 230.0;
        let date_x = pr.right() - 140.0;
        draw::label(
            p,
            Rect::new(cols.x + 32.0, cols.y, 200.0, cols.h),
            tr("Name"),
            m.ui_small,
            c.foreground_dim,
        );
        draw::label_end(
            p,
            Rect::new(size_x, cols.y, 80.0, cols.h),
            tr("Größe"),
            m.ui_small,
            c.foreground_dim,
        );
        draw::label(
            p,
            Rect::new(date_x, cols.y, 130.0, cols.h),
            tr("Geändert"),
            m.ui_small,
            c.foreground_dim,
        );
        let list = Rect::new(pr.x, cols.bottom(), pr.w, pr.bottom() - cols.bottom());
        let visible = (list.h / rh) as usize;
        if pane.cur < pane.scroll {
            pane.scroll = pane.cur;
        } else if visible > 0 && pane.cur >= pane.scroll + visible {
            pane.scroll = pane.cur + 1 - visible;
        }
        if let Some(e) = &pane.error {
            label(
                p,
                Rect::new(list.x + 12.0, list.y + 6.0, list.w - 24.0, 22.0),
                e,
                m.ui,
                c.error,
            );
        }
        p.push_clip(list);
        for (k, e) in pane
            .entries
            .iter()
            .enumerate()
            .skip(pane.scroll)
            .take(visible + 1)
        {
            let y = list.y + (k - pane.scroll) as f32 * rh;
            let r = Rect::new(list.x, y, list.w, rh);
            let marked = pane.marks.contains(&e.name);
            if k == pane.cur && active {
                draw::rect(
                    p,
                    r,
                    if focused {
                        c.list_active
                    } else {
                        c.list_inactive
                    },
                );
            } else if k == pane.cur {
                draw::outline(p, r.inflate(-0.5), 0.0, c.foreground_faint);
            } else if r.contains(pointer) {
                draw::rect(p, r, c.list_hover);
            }
            let (icon, icol) = if e.is_dir {
                (if e.parent { "arrow-up" } else { "folder" }, c.folder)
            } else {
                file_icon(&e.name)
            };
            draw::icon16(p, Rect::new(r.x + 10.0, y, 16.0, rh), icon, icol);
            let mut col = if e.is_dir {
                c.folder
            } else if e.exec {
                c.success
            } else {
                c.foreground
            };
            if e.broken {
                col = c.error;
            } else if e.is_link {
                col = c.info;
            }
            if marked {
                col = c.accent;
                draw::rect(p, Rect::new(r.x, y + 2.0, 3.0, rh - 4.0), c.accent);
            }
            let name = if e.is_link && !e.parent {
                format!("{} → {}", e.name, e.target.clone().unwrap_or_default())
            } else {
                e.name.clone()
            };
            line_text(
                p,
                r.x + 32.0,
                y,
                rh,
                Rect::new(r.x + 32.0, y, (size_x - r.x - 40.0).max(20.0), rh),
                &name,
                if marked { m.ui_bold } else { m.ui },
                col,
            );
            if !e.parent {
                let size = if e.is_dir {
                    pane.sizes
                        .get(&e.name)
                        .map(|(b, _)| fsops::human_size(*b))
                        .unwrap_or_else(|| tr("Ordner").to_owned())
                } else {
                    fsops::human_size(e.size)
                };
                draw::label_end(
                    p,
                    Rect::new(size_x, y, 80.0, rh),
                    &size,
                    m.ui_small,
                    c.foreground_dim,
                );
                draw::label(
                    p,
                    Rect::new(date_x, y, 130.0, rh),
                    &fsops::fmt_time(e.mtime),
                    m.ui_small,
                    c.foreground_dim,
                );
            }
        }
        p.pop_clip();
        if i == 0 {
            draw::vline(p, pr.right() - 1.0, pr.y, pr.h, c.border);
        }
    }
    // Info line at the bottom: the current entry or a message.
    let info = Rect::new(rect.x, rect.bottom() - 24.0, rect.w, 24.0);
    draw::rect(p, info, c.panel_bg);
    draw::hline(p, info.x, info.y, info.w, c.border);
    let text = if let Some(msg) = &d.msg {
        msg.clone()
    } else if let Some(e) = d.panes[d.active].current() {
        if e.parent {
            tr("Übergeordneter Ordner").to_owned()
        } else {
            format!(
                "{}  {}  {}:{}  {}",
                fsops::perm_string(e.mode),
                if e.is_dir {
                    String::new()
                } else {
                    fsops::grouped(e.size) + " B"
                },
                fsops::user_name(e.uid),
                fsops::group_name(e.gid),
                fsops::fmt_time(e.mtime)
            )
        }
    } else {
        String::new()
    };
    label(
        p,
        Rect::new(info.x + 12.0, info.y, info.w - 340.0, info.h),
        &text,
        m.code_small,
        c.foreground_dim,
    );
    let hint = tr("F1 Hilfe · Tab Seite · Leertaste markieren · Strg+K kopieren · Strg+V verschieben · Strg+D löschen");
    draw::label_end(
        p,
        Rect::new(info.right() - 600.0, info.y, 588.0, info.h),
        hint,
        m.ui_small,
        c.foreground_faint,
    );
    if d.show_help {
        paint_help(wb, p, rect);
    }
}

fn paint_help(wb: &Workbench, p: &mut Painter<'_>, rect: Rect) {
    let c = &wb.colors;
    let m = wb.m;
    let rows: Vec<(String, &str)> = crate::commands::COMMANDS
        .iter()
        .filter(|cmd| cmd.id.starts_with("moritzedit.dualPane."))
        .map(|cmd| {
            let keys: Vec<String> = wb
                .keymap
                .keys_for(cmd.id)
                .iter()
                .map(|k| k.display())
                .collect();
            (keys.join(", "), orbit_i18n::tr_text(cmd.title))
        })
        .collect();
    let h = 70.0 + rows.len() as f32 * 22.0 + 66.0;
    let w = 560.0f32.min(rect.w - 40.0);
    let r = Rect::new(
        rect.x + (rect.w - w) / 2.0,
        rect.y + 30.0,
        w,
        h.min(rect.h - 40.0),
    );
    draw::floating(p, r, c);
    draw::label(
        p,
        Rect::new(r.x + 20.0, r.y + 14.0, r.w - 40.0, 30.0),
        tr("Zwei-Ordner-Ansicht"),
        m.title,
        c.foreground,
    );
    let mut y = r.y + 54.0;
    let extra = [
        (tr("Pfeiltasten, Bild auf/ab").to_owned(), tr("Bewegen")),
        (
            tr("Eingabe").to_owned(),
            tr("Ordner öffnen oder Datei im Editor öffnen"),
        ),
        (tr("Rücktaste, ←").to_owned(), tr("Übergeordneter Ordner")),
        (
            tr("Buchstaben").to_owned(),
            tr("Zum nächsten Namen mit diesem Anfang springen"),
        ),
    ];
    for (k, t) in rows
        .iter()
        .map(|(a, b)| (a.clone(), *b))
        .chain(extra.iter().map(|(a, b)| (a.clone(), *b)))
    {
        if y + 22.0 > r.bottom() - 8.0 {
            break;
        }
        draw::label(
            p,
            Rect::new(r.x + 20.0, y, 170.0, 22.0),
            &k,
            m.code_small,
            c.accent_soft,
        );
        draw::label(
            p,
            Rect::new(r.x + 200.0, y, r.w - 220.0, 22.0),
            t,
            m.ui,
            c.foreground,
        );
        y += 22.0;
    }
}

pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    pos: Point,
    button: MouseButton,
    clicks: u32,
    _mods: Modifiers,
) {
    let Some(d) = wb.active_dual() else {
        return;
    };
    if d.show_help {
        d.show_help = false;
        return;
    }
    for i in 0..2 {
        let pr = pane_rect(d, i);
        if !pr.contains(pos) {
            continue;
        }
        d.active = i;
        let list_y = pr.y + 48.0;
        if pos.y < list_y {
            return;
        }
        let k = d.panes[i].scroll + ((pos.y - list_y) / 22.0) as usize;
        if k < d.panes[i].entries.len() {
            d.panes[i].cur = k;
            if button == MouseButton::Right {
                let name = d.panes[i].entries[k].name.clone();
                if !d.panes[i].entries[k].parent && !d.panes[i].marks.contains(&name) {
                    d.panes[i].marks.insert(name);
                }
                let items = vec![
                    (
                        tr("Öffnen").to_owned(),
                        "moritzedit.dualPane.enter".to_owned(),
                    ),
                    (
                        tr("Auf die andere Seite kopieren").to_owned(),
                        "moritzedit.dualPane.copy".to_owned(),
                    ),
                    (
                        tr("Auf die andere Seite verschieben").to_owned(),
                        "moritzedit.dualPane.move".to_owned(),
                    ),
                    (
                        tr("Umbenennen").to_owned(),
                        "moritzedit.dualPane.rename".to_owned(),
                    ),
                    (
                        tr("Löschen").to_owned(),
                        "moritzedit.dualPane.delete".to_owned(),
                    ),
                    (String::new(), String::new()),
                    (
                        tr("Rechte ändern").to_owned(),
                        "moritzedit.dualPane.chmod".to_owned(),
                    ),
                    (
                        tr("Ordnergröße berechnen").to_owned(),
                        "moritzedit.dualPane.size".to_owned(),
                    ),
                    (
                        tr("Terminal hier öffnen").to_owned(),
                        "moritzedit.dualPane.terminal".to_owned(),
                    ),
                    (
                        tr("Als Arbeitsordner öffnen").to_owned(),
                        "moritzedit.dualPane.openFolder".to_owned(),
                    ),
                ];
                overlay::open_context(wb, pos, items);
                return;
            }
            if clicks >= 2 {
                enter(wb, cx, true);
            }
        }
        return;
    }
}

pub fn drag(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn release(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn scroll(wb: &mut Workbench, pos: Point, dy: f32) {
    let Some(d) = wb.active_dual() else {
        return;
    };
    for i in 0..2 {
        if pane_rect(d, i).contains(pos) {
            let steps = (dy / 22.0).round() as isize;
            let p = &mut d.panes[i];
            let max = p.entries.len().saturating_sub(1) as isize;
            p.cur = (p.cur as isize - steps).clamp(0, max) as usize;
        }
    }
}
