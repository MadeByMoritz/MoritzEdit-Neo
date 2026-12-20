// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Source control view (Git), change marks in the gutter and the
//! timeline of a file.

use std::path::{Path, PathBuf};

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::services::git::{self, FileStatus, LogEntry, Status};
use crate::wb::draw::{self, label, line_text};
use crate::wb::field::{LineInput, Outcome};
use crate::wb::quick::{self, Item};
use crate::wb::{overlay, Focus, Workbench};

#[derive(Default)]
pub struct ScmView {
    pub message: LineInput,
    pub scroll: f32,
    pub selected: usize,
    pub staged_collapsed: bool,
    pub changes_collapsed: bool,
    pub focus_input: bool,
    pub timeline: Vec<LogEntry>,
    pub timeline_path: Option<PathBuf>,
    pub history: Vec<LogEntry>,
}

fn git_path(wb: &Workbench) -> String {
    wb.settings.str("git.path")
}

fn root(wb: &Workbench) -> Option<PathBuf> {
    wb.git.status.root.clone()
}

pub fn on_status(wb: &mut Workbench, _cx: &mut Cx<'_>, s: Status) {
    wb.git.status = s;
    // Base texts may have changed after commits.
    let ids: Vec<u64> = wb.docs.keys().copied().collect();
    for id in ids {
        request_base(wb, id);
    }
}

pub fn on_done(wb: &mut Workbench, _cx: &mut Cx<'_>, op: &str, ok: bool, output: &str) {
    wb.git.busy = None;
    if !ok {
        let first = output
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(4)
            .collect::<Vec<_>>()
            .join("\n");
        wb.error(tr!(
            "Git ({op}) ist fehlgeschlagen:\n{out}",
            op = op,
            out = first
        ));
    } else if op == "commit" {
        wb.scm.message.set("");
        let post = wb.settings.str("git.postCommitCommand");
        if post == "push" || post == "sync" {
            let r = root(wb);
            if let (Some(b), Some(r)) = (wb.bridge.clone(), r) {
                git::spawn_op(b.tx, git_path(wb), r, post.clone(), vec![post], None);
            }
        }
    } else if op == "clone" {
        if let Some(dir) = output
            .lines()
            .find_map(|l| l.strip_prefix("Cloning into '"))
            .map(|s| s.trim_end_matches("'...").to_owned())
        {
            let _ = dir;
        }
    }
    wb.refresh_git();
}

pub fn on_base(wb: &mut Workbench, path: &Path, text: Option<String>) {
    let ids: Vec<u64> = wb
        .docs
        .iter()
        .filter(|(_, d)| d.doc.path.as_deref() == Some(path))
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        if let Some(d) = wb.docs.get_mut(&id) {
            d.git_base = text.clone();
            d.git_version = -1;
        }
        update_marks(wb, id);
    }
}

pub fn on_log(wb: &mut Workbench, _cx: &mut Cx<'_>, path: Option<PathBuf>, entries: Vec<LogEntry>) {
    if path.is_some() {
        wb.scm.timeline = entries;
        wb.scm.timeline_path = path;
    } else {
        wb.scm.history = entries.clone();
        let items = entries
            .into_iter()
            .map(|e| Item {
                label: e.subject.clone(),
                description: format!("{} · {} · {}", e.hash, e.author, e.date),
                icon: Some(("commit", wb.colors.foreground_dim)),
                cmd: format!("git.showCommit|{}", e.hash),
                ..Item::default()
            })
            .collect();
        quick::pick(wb, tr("Verlauf"), "", items);
    }
}

pub fn on_branches(wb: &mut Workbench, _cx: &mut Cx<'_>, list: Vec<String>) {
    wb.git.branches = list.clone();
    let cur = wb.git.status.branch.clone();
    let mut items = vec![Item {
        label: tr("+ Neuen Branch erstellen …").to_owned(),
        cmd: "git.branch".into(),
        ..Item::default()
    }];
    for b in list {
        items.push(Item {
            icon: Some(("branch", wb.colors.foreground_dim)),
            checked: b == cur,
            description: if b.contains('/') {
                tr("Remote-Branch").to_owned()
            } else {
                String::new()
            },
            cmd: format!("git.checkoutTo|{b}"),
            label: b,
            ..Item::default()
        });
    }
    quick::pick(wb, tr("Auschecken nach"), tr("Branch auswählen"), items);
}

/// Ask for the HEAD version of a document's file.
pub fn request_base(wb: &mut Workbench, id: u64) {
    let (Some(r), Some(b)) = (root(wb), wb.bridge.clone()) else {
        return;
    };
    let Some(p) = wb.docs.get(&id).and_then(|d| d.doc.path.clone()) else {
        return;
    };
    if !p.starts_with(&r) || wb.settings.str("scm.diffDecorations") == "none" {
        return;
    }
    git::spawn_base(b.tx, git_path(wb), r, p);
}

/// Recompute the gutter marks of a document against its base.
pub fn update_marks(wb: &mut Workbench, id: u64) {
    let untracked = wb
        .docs
        .get(&id)
        .and_then(|d| d.doc.path.as_ref())
        .and_then(|p| wb.git.file(p))
        .is_some_and(|f| f.work == '?');
    let Some(d) = wb.docs.get_mut(&id) else {
        return;
    };
    if d.git_version == d.doc.version {
        return;
    }
    d.git_version = d.doc.version;
    match &d.git_base {
        Some(base) if d.doc.len_chars() < 2_000_000 => {
            let cur = d.doc.text();
            d.git = git::line_marks(base, &cur);
        }
        None if untracked => {
            let n = d.doc.len_lines().saturating_sub(1);
            d.git = vec![(0, n, crate::wb::GitMark::Added)];
        }
        _ => d.git.clear(),
    }
}

pub fn load_timeline(wb: &mut Workbench) {
    let (Some(r), Some(b), Some(p)) = (root(wb), wb.bridge.clone(), wb.active_path()) else {
        return;
    };
    if wb.scm.timeline_path.as_ref() == Some(&p) {
        return;
    }
    let rel = p.strip_prefix(&r).map(Path::to_path_buf).unwrap_or(p);
    git::spawn_log(b.tx, git_path(wb), r, Some(rel));
}

fn rel(wb: &Workbench, f: &FileStatus) -> PathBuf {
    root(wb)
        .map(|r| r.join(&f.path))
        .unwrap_or_else(|| f.path.clone())
}

/// Rows of the SCM list: (staged?, index into files) with headers as None.
fn rows(wb: &Workbench) -> Vec<(bool, Option<usize>)> {
    let files = &wb.git.status.files;
    let mut out = Vec::new();
    let staged: Vec<usize> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.staged())
        .map(|(i, _)| i)
        .collect();
    let changes: Vec<usize> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.unstaged() && f.work != '!')
        .map(|(i, _)| i)
        .collect();
    if !staged.is_empty() {
        out.push((true, None));
        if !wb.scm.staged_collapsed {
            out.extend(staged.into_iter().map(|i| (true, Some(i))));
        }
    }
    out.push((false, None));
    if !wb.scm.changes_collapsed {
        out.extend(changes.into_iter().map(|i| (false, Some(i))));
    }
    out
}

fn input_rect(wb: &Workbench) -> Rect {
    let s = wb.regions.sidebar;
    let lines = wb.scm.message.text.lines().count().clamp(1, 6) as f32;
    Rect::new(
        s.x + 12.0,
        s.y + wb.m.header_h + 2.0,
        s.w - 24.0,
        8.0 + lines * 18.0,
    )
}

fn commit_button(wb: &Workbench) -> Rect {
    let r = input_rect(wb);
    Rect::new(r.x, r.bottom() + 8.0, r.w, 28.0)
}

fn list_top(wb: &Workbench) -> f32 {
    commit_button(wb).bottom() + 10.0
}

fn header_actions(wb: &Workbench) -> [(Rect, &'static str, &'static str); 4] {
    let s = wb.regions.sidebar;
    let a = |i: f32| Rect::new(s.right() - 4.0 - (i + 1.0) * 24.0, s.y + 6.0, 24.0, 24.0);
    [
        (a(0.0), "more", "scm.more"),
        (a(1.0), "refresh", "git.refresh"),
        (a(2.0), "history", "git.viewHistory"),
        (a(3.0), "check", "git.commit"),
    ]
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>) {
    let c = wb.colors.clone();
    let m = wb.m;
    let s = wb.regions.sidebar;
    let hp = wb.pointer;
    if wb.folders.is_empty() {
        label(
            p,
            Rect::new(s.x + 20.0, s.y + m.header_h + 10.0, s.w - 40.0, 22.0),
            tr("Kein Ordner geöffnet."),
            m.ui,
            c.foreground_dim,
        );
        return;
    }
    if wb.git.status.root.is_none() {
        let top = s.y + m.header_h + 10.0;
        label(
            p,
            Rect::new(s.x + 20.0, top, s.w - 40.0, 22.0),
            tr("Der geöffnete Ordner ist kein Git-Repository."),
            m.ui,
            c.foreground_dim,
        );
        let b = Rect::new(s.x + 20.0, top + 34.0, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b,
            tr("Repository initialisieren"),
            true,
            b.contains(hp),
            &c,
            m.ui,
        );
        return;
    }
    for (r, icon, _) in header_actions(wb) {
        draw::tool(p, r, icon, r.contains(hp), false, &c);
    }
    let ir = input_rect(wb);
    let focused = wb.focus == Focus::Sidebar && wb.scm.focus_input;
    let placeholder = tr!(
        "Nachricht (Strg+Eingabe zum Committen auf „{b}“)",
        b = wb.git.status.branch
    );
    draw::round(p, ir, 2.0, c.input_bg);
    draw::outline(
        p,
        ir,
        2.0,
        if focused {
            c.focus_border
        } else {
            c.input_border
        },
    );
    if wb.scm.message.text.is_empty() {
        label(
            p,
            Rect::new(ir.x + 6.0, ir.y + 4.0, ir.w - 12.0, 18.0),
            &placeholder,
            m.ui,
            c.foreground_faint,
        );
    }
    let mut y = ir.y + 4.0;
    let mut offset = 0usize;
    for line in wb.scm.message.text.split('\n') {
        line_text(p, ir.x + 6.0, y, 18.0, ir, line, m.ui, c.foreground);
        let caret = wb.scm.message.caret;
        if focused && caret >= offset && caret <= offset + line.len() {
            let cx_ = p.measure(&line[..caret - offset], m.ui);
            draw::rect(p, Rect::new(ir.x + 6.0 + cx_, y + 2.0, 1.5, 14.0), c.cursor);
        }
        offset += line.len() + 1;
        y += 18.0;
    }
    let cb = commit_button(wb);
    let staged = wb.git.status.files.iter().any(FileStatus::staged);
    let text = if staged || wb.settings.bool("git.enableSmartCommit") {
        tr("✓ Commit")
    } else {
        tr("✓ Commit (alle Änderungen)")
    };
    draw::plastic_button(p, cb, text, true, cb.contains(hp), &c, m.ui);
    if wb.git.status.ahead > 0 || wb.git.status.behind > 0 {
        let sync = tr!(
            "Änderungen synchronisieren {a}↑ {b}↓",
            a = wb.git.status.ahead,
            b = wb.git.status.behind
        );
        let sr = Rect::new(cb.x, cb.y, cb.w, cb.h);
        let _ = (sr, sync);
    }
    // Lists.
    let top = list_top(wb);
    let rh = m.row_h;
    let list = Rect::new(s.x, top, s.w, s.bottom() - top);
    p.push_clip(list);
    let all = rows(wb);
    for (k, (staged, fi)) in all.iter().enumerate() {
        let y = top + k as f32 * rh - wb.scm.scroll;
        let r = Rect::new(s.x, y, s.w, rh);
        if r.bottom() < top || y > s.bottom() {
            continue;
        }
        let selected = k == wb.scm.selected && wb.focus == Focus::Sidebar && !wb.scm.focus_input;
        if selected {
            draw::rect(p, r, c.list_active);
        } else if r.contains(hp) {
            draw::rect(p, r, c.list_hover);
        }
        match fi {
            None => {
                let collapsed = if *staged {
                    wb.scm.staged_collapsed
                } else {
                    wb.scm.changes_collapsed
                };
                draw::icon16(
                    p,
                    Rect::new(r.x + 4.0, y, 16.0, rh),
                    if collapsed {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    c.foreground,
                );
                let title = if *staged {
                    tr("Bereitgestellte Änderungen")
                } else {
                    tr("Änderungen")
                };
                line_text(p, r.x + 22.0, y, rh, r, title, m.ui_bold, c.foreground);
                let n = wb
                    .git
                    .status
                    .files
                    .iter()
                    .filter(|f| {
                        if *staged {
                            f.staged()
                        } else {
                            f.unstaged() && f.work != '!'
                        }
                    })
                    .count();
                draw::badge(p, Point::new(r.right() - 20.0, y + rh / 2.0), n, &c);
                if r.contains(hp) {
                    let icons: &[(&str, &str)] = if *staged {
                        &[("minus", "git.unstageAll")]
                    } else {
                        &[("plus", "git.stageAll"), ("discard", "git.cleanAll")]
                    };
                    for (i, (icon, _)) in icons.iter().enumerate() {
                        let br = Rect::new(r.right() - 44.0 - i as f32 * 22.0, y + 1.0, 20.0, 20.0);
                        draw::tool(p, br, icon, br.contains(hp), false, &c);
                    }
                }
            }
            Some(i) => {
                let f = &wb.git.status.files[*i];
                let name = f
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let (icon, icol) = file_icon(&name);
                draw::icon16(p, Rect::new(r.x + 22.0, y, 16.0, rh), icon, icol);
                let letter = if *staged { f.index } else { f.letter() };
                let col = match letter {
                    'M' => c.git_modified,
                    'A' | 'U' | '?' => c.git_added,
                    'D' => c.git_deleted,
                    'R' | 'C' => c.info,
                    '!' => c.git_conflict,
                    _ => c.foreground,
                };
                let deleted = letter == 'D';
                let w = p.measure(&name, m.ui);
                line_text(
                    p,
                    r.x + 42.0,
                    y,
                    rh,
                    r,
                    &name,
                    m.ui,
                    if deleted { c.foreground_dim } else { col },
                );
                if deleted {
                    draw::hline(p, r.x + 42.0, y + rh / 2.0, w, c.foreground_dim);
                }
                let dir = f
                    .path
                    .parent()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default();
                line_text(
                    p,
                    r.x + 48.0 + w,
                    y,
                    rh,
                    Rect::new(r.x, y, r.w - 80.0, rh),
                    &dir,
                    m.ui_small,
                    c.foreground_dim,
                );
                draw::label_end(
                    p,
                    Rect::new(r.right() - 24.0, y, 16.0, rh),
                    &letter.to_string(),
                    m.ui_small,
                    col,
                );
                if r.contains(hp) {
                    let icons: &[&str] = if *staged {
                        &["minus", "go-to-file"]
                    } else {
                        &["plus", "discard", "go-to-file"]
                    };
                    for (k2, icon) in icons.iter().enumerate() {
                        let br =
                            Rect::new(r.right() - 48.0 - k2 as f32 * 22.0, y + 1.0, 20.0, 20.0);
                        draw::rect(
                            p,
                            br,
                            if selected {
                                c.list_active
                            } else {
                                c.list_hover
                            },
                        );
                        draw::tool(p, br, icon, br.contains(hp), false, &c);
                    }
                }
            }
        }
    }
    p.pop_clip();
}

pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton, clicks: u32) {
    if wb.git.status.root.is_none() {
        let s = wb.regions.sidebar;
        if Rect::new(s.x + 20.0, s.y + wb.m.header_h + 44.0, s.w - 40.0, 28.0).contains(pos) {
            command(wb, cx, "git.init", None);
        }
        return;
    }
    for (r, _, cmd) in header_actions(wb) {
        if r.contains(pos) {
            if cmd == "scm.more" {
                let items = vec![
                    (tr("Pull").to_owned(), "git.pull".to_owned()),
                    (tr("Push").to_owned(), "git.push".to_owned()),
                    (tr("Fetch").to_owned(), "git.fetch".to_owned()),
                    (tr("Synchronisieren").to_owned(), "git.sync".to_owned()),
                    (String::new(), String::new()),
                    (
                        tr("Commit ergänzen (amend)").to_owned(),
                        "git.commitAmend".to_owned(),
                    ),
                    (tr("Branch erstellen …").to_owned(), "git.branch".to_owned()),
                    (
                        tr("Auschecken nach …").to_owned(),
                        "git.checkout".to_owned(),
                    ),
                    (
                        tr("Branch zusammenführen …").to_owned(),
                        "git.merge".to_owned(),
                    ),
                    (String::new(), String::new()),
                    (tr("Stash").to_owned(), "git.stash".to_owned()),
                    (
                        tr("Letzten Stash anwenden und entfernen").to_owned(),
                        "git.stashPop".to_owned(),
                    ),
                ];
                overlay::open_context(wb, Point::new(r.x - 220.0, r.bottom()), items);
            } else {
                command(wb, cx, cmd, None);
            }
            return;
        }
    }
    if input_rect(wb).contains(pos) {
        wb.scm.focus_input = true;
        return;
    }
    if commit_button(wb).contains(pos) {
        command(wb, cx, "git.commit", None);
        return;
    }
    wb.scm.focus_input = false;
    let top = list_top(wb);
    let k = ((pos.y - top + wb.scm.scroll) / wb.m.row_h) as usize;
    let all = rows(wb);
    let Some((staged, fi)) = all.get(k).copied() else {
        return;
    };
    wb.scm.selected = k;
    let s = wb.regions.sidebar;
    let y = top + k as f32 * wb.m.row_h - wb.scm.scroll;
    match fi {
        None => {
            let icons: &[&str] = if staged {
                &["git.unstageAll"]
            } else {
                &["git.stageAll", "git.cleanAll"]
            };
            for (i, cmd) in icons.iter().enumerate() {
                if Rect::new(s.right() - 44.0 - i as f32 * 22.0, y + 1.0, 20.0, 20.0).contains(pos)
                {
                    command(wb, cx, cmd, None);
                    return;
                }
            }
            if staged {
                wb.scm.staged_collapsed = !wb.scm.staged_collapsed;
            } else {
                wb.scm.changes_collapsed = !wb.scm.changes_collapsed;
            }
        }
        Some(i) => {
            let path = rel(wb, &wb.git.status.files[i]);
            let ps = path.display().to_string();
            let icons: &[&str] = if staged {
                &["git.unstage", "git.openFile"]
            } else {
                &["git.stage", "git.clean", "git.openFile"]
            };
            for (k2, cmd) in icons.iter().enumerate() {
                if Rect::new(s.right() - 48.0 - k2 as f32 * 22.0, y + 1.0, 20.0, 20.0).contains(pos)
                {
                    command(wb, cx, cmd, Some(ps));
                    return;
                }
            }
            if button == MouseButton::Right {
                let mut items = vec![
                    (
                        tr("Änderungen öffnen").to_owned(),
                        format!("git.openChange|{ps}"),
                    ),
                    (tr("Datei öffnen").to_owned(), format!("git.openFile|{ps}")),
                ];
                if staged {
                    items.push((
                        tr("Aus dem Index nehmen").to_owned(),
                        format!("git.unstage|{ps}"),
                    ));
                } else {
                    items.push((tr("Bereitstellen").to_owned(), format!("git.stage|{ps}")));
                    items.push((
                        tr("Änderungen verwerfen").to_owned(),
                        format!("git.clean|{ps}"),
                    ));
                }
                items.push((
                    tr("Zu .gitignore hinzufügen").to_owned(),
                    format!("git.ignore|{ps}"),
                ));
                overlay::open_context(wb, pos, items);
                return;
            }
            let _ = clicks;
            command(wb, cx, "git.openChange", Some(ps));
        }
    }
}

pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    if wb.scm.focus_input {
        if k.keysym.is_enter() && k.mods.ctrl {
            command(wb, cx, "git.commit", None);
            return true;
        }
        if k.keysym.is_enter() {
            wb.scm.message.text.insert(wb.scm.message.caret, '\n');
            wb.scm.message.caret += 1;
            wb.scm.message.anchor = wb.scm.message.caret;
            return true;
        }
        return match wb.scm.message.key(cx, k) {
            Outcome::Cancel => {
                wb.scm.focus_input = false;
                true
            }
            Outcome::Ignored => false,
            _ => true,
        };
    }
    let n = rows(wb).len();
    match k.keysym {
        Keysym::UP => wb.scm.selected = wb.scm.selected.saturating_sub(1),
        Keysym::DOWN => wb.scm.selected = (wb.scm.selected + 1).min(n.saturating_sub(1)),
        s if s.is_enter() => {
            if let Some((_, Some(i))) = rows(wb).get(wb.scm.selected).copied() {
                let p = rel(wb, &wb.git.status.files[i]).display().to_string();
                command(wb, cx, "git.openChange", Some(p));
            }
        }
        _ => return false,
    }
    true
}

pub fn paint_timeline(wb: &mut Workbench, p: &mut Painter<'_>, body: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    load_timeline(wb);
    if wb.scm.timeline.is_empty() {
        label(
            p,
            Rect::new(body.x + 20.0, body.y + 4.0, body.w - 30.0, 22.0),
            tr("Keine Zeitachse für diese Datei."),
            m.ui_small,
            c.foreground_dim,
        );
        return;
    }
    let rh = m.row_h;
    for (k, e) in wb.scm.timeline.iter().enumerate() {
        let y = body.y + k as f32 * rh - wb.explorer.timeline_scroll;
        let r = Rect::new(body.x, y, body.w, rh);
        if r.contains(wb.pointer) {
            draw::rect(p, r, c.list_hover);
        }
        draw::icon16(
            p,
            Rect::new(r.x + 20.0, y, 16.0, rh),
            "commit",
            c.foreground_dim,
        );
        let w = p.measure(&e.subject, m.ui);
        line_text(p, r.x + 40.0, y, rh, r, &e.subject, m.ui, c.foreground);
        line_text(
            p,
            r.x + 48.0 + w,
            y,
            rh,
            r,
            &format!("{} · {}", e.author, e.date),
            m.ui_small,
            c.foreground_dim,
        );
    }
}

pub fn press_timeline(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, body: Rect) {
    let k = ((pos.y - body.y + wb.explorer.timeline_scroll) / wb.m.row_h) as usize;
    if let Some(e) = wb.scm.timeline.get(k).cloned() {
        if let Some(p) = wb.scm.timeline_path.clone() {
            command(
                wb,
                cx,
                "git.diffAt",
                Some(format!("{}|{}", e.hash, p.display())),
            );
        }
    }
}

/// Text of a file in a revision (blocking, small files).
fn show_rev(wb: &Workbench, rev: &str, rel: &Path) -> Option<String> {
    let r = root(wb)?;
    let spec = format!("{rev}:{}", rel.to_string_lossy());
    let g = git_path(wb);
    let g = if g.is_empty() { "git".to_owned() } else { g };
    match crate::services::run_capture(&g, &["show", &spec], Some(&r), None) {
        Ok((true, out, _)) => Some(out),
        _ => None,
    }
}

pub fn command(wb: &mut Workbench, cx: &mut Cx<'_>, cmd: &str, a: Option<String>) {
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    let git = git_path(wb);
    let folder = wb.folder().map(Path::to_path_buf);
    let r = root(wb);
    let op = |wb: &mut Workbench, name: &str, args: Vec<String>, stdin: Option<String>| {
        if let Some(r) = root(wb) {
            wb.git.busy = Some(name.to_owned());
            git::spawn_op(b.tx.clone(), git_path(wb), r, name.to_owned(), args, stdin);
        }
    };
    let rel_of = |p: &str| -> String {
        r.as_ref()
            .and_then(|r| {
                Path::new(p)
                    .strip_prefix(r)
                    .ok()
                    .map(|x| x.display().to_string())
            })
            .unwrap_or_else(|| p.to_owned())
    };
    match cmd {
        "git.refresh" => wb.refresh_git(),
        "git.init" => {
            if let Some(f) = folder {
                git::spawn_op(b.tx, git, f, "init".into(), vec!["init".into()], None);
            }
        }
        "git.clone" => quick::prompt(
            wb,
            tr("Repository klonen"),
            tr("URL des Repositorys"),
            "",
            "git.cloneUrl",
        ),
        "git.cloneUrl" => {
            if let Some(url) = a.filter(|u| !u.is_empty()) {
                let parent = folder
                    .and_then(|f| f.parent().map(Path::to_path_buf))
                    .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()));
                git::spawn_op(
                    b.tx,
                    git,
                    parent,
                    "clone".into(),
                    vec!["clone".into(), "--progress".into(), url],
                    None,
                );
                wb.info(tr("Klonen gestartet; die Ausgabe steht im Kanal „Git“."));
            }
        }
        "git.commit" | "git.commitAll" | "git.commitAmend" => {
            let msg = wb.scm.message.text.trim().to_owned();
            let amend = cmd == "git.commitAmend";
            if msg.is_empty() && !amend {
                wb.view = crate::wb::View::Scm;
                wb.sidebar_visible = true;
                wb.focus = Focus::Sidebar;
                wb.scm.focus_input = true;
                wb.status_message(tr("Bitte eine Commit-Nachricht eingeben.").to_owned());
                return;
            }
            let staged = wb.git.status.files.iter().any(FileStatus::staged);
            let mut args = vec!["commit".to_owned()];
            if cmd == "git.commitAll" || (!staged && !amend) {
                args.push("--all".into());
            }
            if amend {
                args.push("--amend".into());
                if msg.is_empty() {
                    args.push("--no-edit".into());
                }
            }
            if !msg.is_empty() {
                args.push("--file=-".into());
            }
            op(wb, "commit", args, (!msg.is_empty()).then_some(msg));
        }
        "git.stageAll" => op(wb, "add", vec!["add".into(), "--all".into()], None),
        "git.unstageAll" => op(wb, "reset", vec!["reset".into(), "-q".into()], None),
        "git.stage" => {
            let p = a.or_else(|| wb.active_path().map(|p| p.display().to_string()));
            if let Some(p) = p {
                op(wb, "add", vec!["add".into(), "--".into(), rel_of(&p)], None);
            }
        }
        "git.unstage" => {
            let p = a.or_else(|| wb.active_path().map(|p| p.display().to_string()));
            if let Some(p) = p {
                op(
                    wb,
                    "reset",
                    vec!["reset".into(), "-q".into(), "--".into(), rel_of(&p)],
                    None,
                );
            }
        }
        "git.clean" => {
            let Some(p) = a else {
                return;
            };
            let untracked = wb.git.status.files.iter().any(|f| {
                f.work == '?' && r.as_ref().map(|r| r.join(&f.path)) == Some(PathBuf::from(&p))
            });
            overlay::ask(
                wb,
                2,
                &tr!("Änderungen an „{p}“ verwerfen?", p = rel_of(&p)),
                if untracked {
                    tr("Die neue Datei wird gelöscht.")
                } else {
                    tr("Das lässt sich nicht rückgängig machen.")
                },
                vec![
                    (
                        tr("Verwerfen").to_owned(),
                        format!("git.cleanConfirmed|{p}"),
                    ),
                    (tr("Abbrechen").to_owned(), String::new()),
                ],
            );
        }
        "git.cleanConfirmed" => {
            let Some(p) = a else {
                return;
            };
            let untracked = wb.git.status.files.iter().any(|f| {
                f.work == '?' && r.as_ref().map(|r| r.join(&f.path)) == Some(PathBuf::from(&p))
            });
            if untracked {
                let _ = crate::services::fsops::trash(Path::new(&p));
                wb.refresh_git();
            } else {
                op(
                    wb,
                    "checkout",
                    vec!["checkout".into(), "--".into(), rel_of(&p)],
                    None,
                );
            }
        }
        "git.cleanAll" => overlay::ask(
            wb,
            2,
            tr("Alle Änderungen verwerfen?"),
            tr("Alle nicht bereitgestellten Änderungen gehen verloren."),
            vec![
                (
                    tr("Alle verwerfen").to_owned(),
                    "git.cleanAllConfirmed".into(),
                ),
                (tr("Abbrechen").to_owned(), String::new()),
            ],
        ),
        "git.cleanAllConfirmed" => op(
            wb,
            "checkout",
            vec!["checkout".into(), "--".into(), ".".into()],
            None,
        ),
        "git.checkout" => {
            if let Some(r) = r {
                git::spawn_branches(b.tx, git, r);
            }
        }
        "git.checkoutTo" => {
            if let Some(br) = a {
                let local = br
                    .split_once('/')
                    .filter(|_| br.starts_with("origin/"))
                    .map(|(_, l)| l.to_owned());
                let args = match local {
                    Some(l) if !wb.git.branches.contains(&l) => {
                        vec!["checkout".into(), "-b".into(), l, "--track".into(), br]
                    }
                    Some(l) => vec!["checkout".into(), l],
                    None => vec!["checkout".into(), br],
                };
                op(wb, "checkout", args, None);
            }
        }
        "git.branch" => quick::prompt(
            wb,
            tr("Branch erstellen"),
            tr("Name des neuen Branches"),
            "",
            "git.branchNamed",
        ),
        "git.branchNamed" => {
            if let Some(n) = a.filter(|n| !n.trim().is_empty()) {
                op(
                    wb,
                    "branch",
                    vec!["checkout".into(), "-b".into(), n.trim().replace(' ', "-")],
                    None,
                );
            }
        }
        "git.deleteBranch" => quick::prompt(
            wb,
            tr("Branch löschen"),
            tr("Name des Branches"),
            "",
            "git.deleteNamed",
        ),
        "git.deleteNamed" => {
            if let Some(n) = a {
                op(wb, "branch", vec!["branch".into(), "-d".into(), n], None);
            }
        }
        "git.merge" => quick::prompt(
            wb,
            tr("Branch zusammenführen"),
            tr("Branch, der in den aktuellen geführt wird"),
            "",
            "git.mergeNamed",
        ),
        "git.mergeNamed" => {
            if let Some(n) = a {
                op(wb, "merge", vec!["merge".into(), n], None);
            }
        }
        "git.pull" => op(wb, "pull", vec!["pull".into()], None),
        "git.push" => {
            let has_up = wb.git.status.upstream.is_some();
            let args = if has_up {
                vec!["push".into()]
            } else {
                vec![
                    "push".into(),
                    "--set-upstream".into(),
                    "origin".into(),
                    wb.git.status.branch.clone(),
                ]
            };
            op(wb, "push", args, None);
        }
        "git.sync" => {
            if wb.settings.bool("git.confirmSync") && a.is_none() {
                overlay::ask(
                    wb,
                    3,
                    tr("Änderungen synchronisieren?"),
                    tr("Erst Pull, dann Push mit dem Remote-Branch."),
                    vec![
                        (tr("OK").to_owned(), "git.sync|yes".into()),
                        (tr("Abbrechen").to_owned(), String::new()),
                    ],
                );
                return;
            }
            op(wb, "sync", vec!["pull".into()], None);
            op(wb, "push", vec!["push".into()], None);
        }
        "git.fetch" => op(
            wb,
            "fetch",
            vec!["fetch".into(), "--all".into(), "--prune".into()],
            None,
        ),
        "git.stash" => op(
            wb,
            "stash",
            vec!["stash".into(), "push".into(), "--include-untracked".into()],
            None,
        ),
        "git.stashPop" => op(wb, "stash", vec!["stash".into(), "pop".into()], None),
        "git.ignore" => {
            if let (Some(p), Some(r)) = (a, r.clone()) {
                let line = format!("{}\n", rel_of(&p));
                let gi = r.join(".gitignore");
                let mut text = std::fs::read_to_string(&gi).unwrap_or_default();
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&line);
                let _ = std::fs::write(gi, text);
                wb.refresh_git();
            }
        }
        "git.openFile" => {
            let p = a.map(PathBuf::from).or_else(|| wb.active_path());
            if let Some(p) = p {
                crate::wb::files::open_path(wb, cx, &p, false, None);
                wb.focus = Focus::Editor;
            }
        }
        "git.openChange" => {
            let p = a.map(PathBuf::from).or_else(|| wb.active_path());
            let (Some(p), Some(rr)) = (p, r) else {
                return;
            };
            let relp = p
                .strip_prefix(&rr)
                .map(Path::to_path_buf)
                .unwrap_or(p.clone());
            let base = show_rev(wb, "HEAD", &relp).unwrap_or_default();
            let cur = std::fs::read_to_string(&p).unwrap_or_default();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::wb::pages::open_diff(
                wb,
                cx,
                &tr!("{n} (Arbeitsstruktur)", n = name),
                base,
                cur,
                Some(p),
            );
        }
        "git.diffAt" => {
            let Some(s) = a else {
                return;
            };
            let Some((hash, p)) = s.split_once('|') else {
                return;
            };
            let p = PathBuf::from(p);
            let old = show_rev(wb, &format!("{hash}~1"), &p).unwrap_or_default();
            let new = show_rev(wb, hash, &p).unwrap_or_default();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::wb::pages::open_diff(wb, cx, &format!("{name} ({hash})"), old, new, None);
        }
        "git.viewHistory" => {
            if let Some(r) = r {
                git::spawn_log(b.tx, git, r, None);
            }
        }
        "git.showCommit" => {
            if let (Some(h), Some(rr)) = (a, r) {
                let g = if git.is_empty() {
                    "git".to_owned()
                } else {
                    git
                };
                if let Ok((_, out, _)) = crate::services::run_capture(
                    &g,
                    &["show", "--stat", "--patch", &h],
                    Some(&rr),
                    None,
                ) {
                    crate::wb::files::new_untitled(wb, cx, Some(("diff", out)));
                    if let Some((_, d)) = wb.active_text() {
                        d.doc.readonly = true;
                        d.doc.mark_saved();
                    }
                }
            }
        }
        "git.blame" => {
            let (Some(p), Some(rr)) = (wb.active_path(), r) else {
                return;
            };
            let g = if git.is_empty() {
                "git".to_owned()
            } else {
                git
            };
            let relp = p
                .strip_prefix(&rr)
                .map(Path::to_path_buf)
                .unwrap_or(p.clone());
            if let Ok((true, out, _)) = crate::services::run_capture(
                &g,
                &["blame", "--date=short", "--", &relp.to_string_lossy()],
                Some(&rr),
                None,
            ) {
                crate::wb::files::new_untitled(wb, cx, Some(("plaintext", out)));
                if let Some((_, d)) = wb.active_text() {
                    d.doc.readonly = true;
                    d.doc.mark_saved();
                }
            }
        }
        _ => {}
    }
}
