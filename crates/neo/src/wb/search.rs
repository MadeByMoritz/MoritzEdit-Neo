// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The search view: find and replace across the workspace.

use std::path::PathBuf;

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::services::search::{self as svc, Event, Match};
use crate::text::find::{self, FindOptions};
use crate::wb::draw::{self, label, line_text};
use crate::wb::field::{LineInput, Outcome};
use crate::wb::quick::Item;
use crate::wb::{overlay, Focus, Workbench};

#[derive(Debug, Clone)]
pub struct FileResult {
    pub path: PathBuf,
    pub matches: Vec<Match>,
    pub collapsed: bool,
}

#[derive(Default)]
pub struct SearchView {
    pub query: LineInput,
    pub replace: LineInput,
    pub include: LineInput,
    pub exclude: LineInput,
    pub opts: FindOptions,
    pub replace_visible: bool,
    pub show_details: bool,
    /// 0 query, 1 replace, 2 include, 3 exclude.
    pub focus: usize,
    pub results: Vec<FileResult>,
    pub generation: u64,
    pub running: bool,
    pub limited: bool,
    pub scroll: f32,
    pub selected: usize,
    pub error: Option<String>,
    pub tree: bool,
}

struct Layout {
    toggle: Rect,
    query: Rect,
    case: Rect,
    word: Rect,
    regex: Rect,
    replace: Rect,
    preserve: Rect,
    replace_all: Rect,
    details: Rect,
    include: Rect,
    exclude: Rect,
    summary: Rect,
    list: Rect,
    actions: [(Rect, &'static str, &'static str); 3],
}

fn layout(wb: &Workbench) -> Layout {
    let s = wb.regions.sidebar;
    let top = s.y + wb.m.header_h;
    let x = s.x + 22.0;
    let w = s.w - 34.0;
    let query = Rect::new(x, top + 2.0, w, 26.0);
    let opt = |i: f32| {
        Rect::new(
            query.right() - 3.0 - (3.0 - i) * 22.0,
            query.y + 3.0,
            20.0,
            20.0,
        )
    };
    let mut y = query.bottom() + 6.0;
    let replace = Rect::new(x, y, w - 26.0, 26.0);
    if wb.search.replace_visible {
        y = replace.bottom() + 6.0;
    }
    let details = Rect::new(s.right() - 30.0, y, 24.0, 20.0);
    y += 22.0;
    let include = Rect::new(x, y + 16.0, w, 26.0);
    let exclude = Rect::new(x, include.bottom() + 22.0, w, 26.0);
    if wb.search.show_details {
        y = exclude.bottom() + 8.0;
    }
    let summary = Rect::new(s.x + 12.0, y, s.w - 24.0, 22.0);
    let list = Rect::new(
        s.x,
        summary.bottom() + 2.0,
        s.w,
        (s.bottom() - summary.bottom() - 2.0).max(0.0),
    );
    let hx = s.right() - 4.0;
    let a = |i: f32| Rect::new(hx - (i + 1.0) * 24.0, s.y + 6.0, 24.0, 24.0);
    Layout {
        toggle: Rect::new(
            s.x + 4.0,
            query.y,
            16.0,
            if wb.search.replace_visible {
                58.0
            } else {
                26.0
            },
        ),
        query,
        case: opt(0.0),
        word: opt(1.0),
        regex: opt(2.0),
        replace,
        preserve: Rect::new(replace.right() - 23.0, replace.y + 3.0, 20.0, 20.0),
        replace_all: Rect::new(replace.right() + 4.0, replace.y + 3.0, 20.0, 20.0),
        details,
        include,
        exclude,
        summary,
        list,
        actions: [
            (a(0.0), "collapse-all", "search.collapseAll"),
            (a(1.0), "clear-all", "search.clear"),
            (a(2.0), "refresh", "search.refresh"),
        ],
    }
}

fn opts_for(wb: &Workbench) -> FindOptions {
    let mut o = wb.search.opts.clone();
    if wb.settings.bool("search.smartCase") && wb.search.query.text.chars().any(char::is_uppercase)
    {
        o.case_sensitive = true;
    }
    o
}

/// Start (or restart) the search.
pub fn start(wb: &mut Workbench) {
    wb.search.results.clear();
    wb.search.selected = 0;
    wb.search.scroll = 0.0;
    wb.search.error = None;
    wb.search.limited = false;
    if wb.search.query.text.is_empty() || wb.folders.is_empty() {
        wb.search.running = false;
        if wb.folders.is_empty() && !wb.search.query.text.is_empty() {
            wb.search.error = Some(tr("Zum Suchen zuerst einen Ordner öffnen.").to_owned());
        }
        return;
    }
    let re = match find::build(&wb.search.query.text, &opts_for(wb)) {
        Ok(r) => r,
        Err(e) => {
            wb.search.error = Some(e.to_string());
            return;
        }
    };
    wb.search.generation += 1;
    wb.search.running = true;
    let split = |s: &str| {
        s.split(',')
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
    };
    let mut exclude = split(&wb.search.exclude.text);
    exclude.extend(wb.settings.globs("search.exclude"));
    exclude.extend(wb.settings.globs("files.exclude"));
    let q = svc::Query {
        generation: wb.search.generation,
        folders: wb.folders.clone(),
        re,
        include: split(&wb.search.include.text),
        exclude,
        use_ignore: wb.settings.bool("search.useIgnoreFiles"),
        follow: wb.settings.bool("search.followSymlinks"),
        max: wb.settings.num("search.maxResults").max(100.0) as usize,
    };
    if let Some(b) = &wb.bridge {
        svc::spawn(b.tx.clone(), q);
    }
}

pub fn on_event(wb: &mut Workbench, ev: Event) {
    match ev {
        Event::File {
            generation,
            path,
            matches,
        } => {
            if generation == wb.search.generation {
                let collapsed = wb.settings.str("search.collapseResults") == "alwaysCollapse";
                wb.search.results.push(FileResult {
                    path,
                    matches,
                    collapsed,
                });
            }
        }
        Event::Done {
            generation,
            limited,
            ..
        } => {
            if generation == wb.search.generation {
                wb.search.running = false;
                wb.search.limited = limited;
                wb.search.results.sort_by(|a, b| a.path.cmp(&b.path));
            }
        }
    }
}

/// Rows: (file index, match index or None for the file row).
fn rows(wb: &Workbench) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for (fi, f) in wb.search.results.iter().enumerate() {
        out.push((fi, None));
        if !f.collapsed {
            for mi in 0..f.matches.len() {
                out.push((fi, Some(mi)));
            }
        }
    }
    out
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>) {
    let c = wb.colors.clone();
    let m = wb.m;
    let l = layout(wb);
    let focused = wb.focus == Focus::Sidebar;
    let hp = wb.pointer;
    for (r, icon, _) in l.actions {
        draw::tool(p, r, icon, r.contains(hp), false, &c);
    }
    draw::icon16(
        p,
        l.toggle,
        if wb.search.replace_visible {
            "chevron-down"
        } else {
            "chevron-right"
        },
        c.foreground,
    );
    let s = &wb.search;
    draw::input(
        p,
        l.query,
        &s.query.text,
        tr("Suchen"),
        Some(s.query.caret),
        Some(s.query.selection()),
        focused && s.focus == 0,
        &c,
        m.ui,
    );
    draw::tool(
        p,
        l.case,
        "case",
        l.case.contains(hp),
        s.opts.case_sensitive,
        &c,
    );
    draw::tool(
        p,
        l.word,
        "word",
        l.word.contains(hp),
        s.opts.whole_word,
        &c,
    );
    draw::tool(p, l.regex, "regex", l.regex.contains(hp), s.opts.regex, &c);
    if s.replace_visible {
        draw::input(
            p,
            l.replace,
            &s.replace.text,
            tr("Ersetzen"),
            Some(s.replace.caret),
            Some(s.replace.selection()),
            focused && s.focus == 1,
            &c,
            m.ui,
        );
        draw::tool(
            p,
            l.preserve,
            "preserve-case",
            l.preserve.contains(hp),
            s.opts.preserve_case,
            &c,
        );
        draw::tool(
            p,
            l.replace_all,
            "replace-all",
            l.replace_all.contains(hp),
            false,
            &c,
        );
    }
    draw::tool(
        p,
        l.details,
        "more",
        l.details.contains(hp),
        s.show_details,
        &c,
    );
    if s.show_details {
        label(
            p,
            Rect::new(l.include.x, l.include.y - 17.0, l.include.w, 16.0),
            tr("Einzuschließende Dateien"),
            m.ui_small,
            c.foreground_dim,
        );
        draw::input(
            p,
            l.include,
            &s.include.text,
            tr("z. B. *.py, src/**/include"),
            Some(s.include.caret),
            None,
            focused && s.focus == 2,
            &c,
            m.ui,
        );
        label(
            p,
            Rect::new(l.exclude.x, l.exclude.y - 17.0, l.exclude.w, 16.0),
            tr("Auszuschließende Dateien"),
            m.ui_small,
            c.foreground_dim,
        );
        draw::input(
            p,
            l.exclude,
            &s.exclude.text,
            tr("z. B. *.log, build/"),
            Some(s.exclude.caret),
            None,
            focused && s.focus == 3,
            &c,
            m.ui,
        );
    }
    let total: usize = s.results.iter().map(|f| f.matches.len()).sum();
    let summary = if let Some(e) = &s.error {
        e.clone()
    } else if s.query.text.is_empty() {
        String::new()
    } else if s.running {
        tr!("Suche läuft … {n} Ergebnisse", n = total)
    } else if total == 0 {
        tr("Keine Ergebnisse gefunden. Einstellungen für Ausschlüsse prüfen und .gitignore beachten.").to_owned()
    } else {
        let mut t = tr!(
            "{n} Ergebnisse in {f} Dateien",
            n = total,
            f = s.results.len()
        );
        if s.limited {
            t.push_str(&tr(" (begrenzt)"));
        }
        t
    };
    let scol = if s.error.is_some() {
        c.error
    } else {
        c.foreground_dim
    };
    label(p, l.summary, &summary, m.ui_small, scol);
    // Results.
    let list = l.list;
    let rh = m.row_h;
    let all = rows(wb);
    let first = (wb.search.scroll / rh) as usize;
    let n = (list.h / rh) as usize + 2;
    p.push_clip(list);
    for (k, (fi, mi)) in all.iter().enumerate().skip(first).take(n) {
        let y = list.y + k as f32 * rh - wb.search.scroll;
        let r = Rect::new(list.x, y, list.w, rh);
        if k == wb.search.selected && focused {
            draw::rect(p, r, c.list_active);
        } else if r.contains(hp) {
            draw::rect(p, r, c.list_hover);
        }
        let f = &wb.search.results[*fi];
        match mi {
            None => {
                draw::icon16(
                    p,
                    Rect::new(r.x + 6.0, y, 16.0, rh),
                    if f.collapsed {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    c.foreground_dim,
                );
                let name = f
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let (icon, icol) = file_icon(&name);
                draw::icon16(p, Rect::new(r.x + 24.0, y, 16.0, rh), icon, icol);
                let w = p.measure(&name, m.ui);
                line_text(p, r.x + 44.0, y, rh, r, &name, m.ui, c.foreground);
                let dir = f
                    .path
                    .parent()
                    .and_then(|d| wb.folders.iter().find_map(|fo| d.strip_prefix(fo).ok()))
                    .map(|d| d.display().to_string())
                    .unwrap_or_default();
                line_text(
                    p,
                    r.x + 52.0 + w,
                    y,
                    rh,
                    Rect::new(r.x, y, r.w - 40.0, rh),
                    &dir,
                    m.ui_small,
                    c.foreground_dim,
                );
                draw::badge(
                    p,
                    Point::new(r.right() - 20.0, y + rh / 2.0),
                    f.matches.len(),
                    &c,
                );
            }
            Some(mi) => {
                let mt = &f.matches[*mi];
                // Some context before the match.
                let chars: Vec<char> = mt.text.chars().collect();
                let ctx_start = mt.start.saturating_sub(24);
                let before: String = chars[ctx_start..mt.start.min(chars.len())]
                    .iter()
                    .collect::<String>()
                    .trim_start()
                    .to_owned();
                let matched: String = chars[mt.start.min(chars.len())..mt.end.min(chars.len())]
                    .iter()
                    .collect();
                let after: String = chars[mt.end.min(chars.len())..].iter().collect();
                let mut x = r.x + 40.0;
                if wb.settings.bool("search.showLineNumbers") {
                    let ln = format!("{}", mt.line + 1);
                    line_text(p, x, y, rh, r, &ln, m.ui_small, c.foreground_dim);
                    x += 30.0;
                }
                let wb_ = p.measure(&before, m.ui);
                line_text(p, x, y, rh, r, &before, m.ui, c.foreground_dim);
                x += wb_;
                let wm = p.measure(&matched, m.ui);
                if wb.search.replace_visible && !wb.search.replace.text.is_empty() {
                    draw::rect(p, Rect::new(x, y + 3.0, wm, rh - 6.0), c.diff_removed);
                    line_text(p, x, y, rh, r, &matched, m.ui, c.foreground);
                    x += wm;
                    let rep = wb.search.replace.text.clone();
                    let wr = p.measure(&rep, m.ui);
                    draw::rect(p, Rect::new(x, y + 3.0, wr, rh - 6.0), c.diff_inserted);
                    line_text(p, x, y, rh, r, &rep, m.ui, c.foreground);
                    x += wr;
                } else {
                    draw::rect(p, Rect::new(x, y + 3.0, wm, rh - 6.0), c.find_match);
                    line_text(p, x, y, rh, r, &matched, m.ui, c.foreground);
                    x += wm;
                }
                line_text(p, x, y, rh, r, &after, m.ui, c.foreground_dim);
            }
        }
    }
    p.pop_clip();
}

fn field(wb: &mut Workbench) -> &mut LineInput {
    match wb.search.focus {
        1 => &mut wb.search.replace,
        2 => &mut wb.search.include,
        3 => &mut wb.search.exclude,
        _ => &mut wb.search.query,
    }
}

pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton, _clicks: u32) {
    let l = layout(wb);
    for (r, _, cmd) in l.actions {
        if r.contains(pos) {
            command(wb, cx, cmd, None);
            return;
        }
    }
    let s = &mut wb.search;
    if l.toggle.contains(pos) {
        s.replace_visible = !s.replace_visible;
    } else if l.case.contains(pos) {
        s.opts.case_sensitive = !s.opts.case_sensitive;
        start(wb);
    } else if l.word.contains(pos) {
        s.opts.whole_word = !s.opts.whole_word;
        start(wb);
    } else if l.regex.contains(pos) {
        s.opts.regex = !s.opts.regex;
        start(wb);
    } else if l.query.contains(pos) {
        s.focus = 0;
    } else if s.replace_visible && l.preserve.contains(pos) {
        s.opts.preserve_case = !s.opts.preserve_case;
    } else if s.replace_visible && l.replace_all.contains(pos) {
        replace_all(wb, cx, false);
    } else if s.replace_visible && l.replace.contains(pos) {
        s.focus = 1;
    } else if l.details.contains(pos) {
        s.show_details = !s.show_details;
    } else if s.show_details && l.include.contains(pos) {
        s.focus = 2;
    } else if s.show_details && l.exclude.contains(pos) {
        s.focus = 3;
    } else if l.list.contains(pos) {
        let k = ((pos.y - l.list.y + s.scroll) / wb.m.row_h) as usize;
        let all = rows(wb);
        if let Some((fi, mi)) = all.get(k).copied() {
            wb.search.selected = k;
            match mi {
                None => {
                    if button == MouseButton::Right {
                        let ps = wb.search.results[fi].path.display().to_string();
                        overlay::open_context(
                            wb,
                            pos,
                            vec![
                                (
                                    tr("Alle in Datei ersetzen").to_owned(),
                                    format!("search.replaceFile|{fi}"),
                                ),
                                (
                                    tr("Verwerfen").to_owned(),
                                    format!("search.dismissFile|{fi}"),
                                ),
                                (tr("Pfad kopieren").to_owned(), format!("copyFilePath|{ps}")),
                            ],
                        );
                    } else {
                        let f = &mut wb.search.results[fi];
                        f.collapsed = !f.collapsed;
                    }
                }
                Some(mi) => open_match(wb, cx, fi, mi),
            }
        }
    }
}

fn open_match(wb: &mut Workbench, cx: &mut Cx<'_>, fi: usize, mi: usize) {
    let f = &wb.search.results[fi];
    let mt = f.matches[mi].clone();
    let path = f.path.clone();
    crate::wb::files::open_path(wb, cx, &path, true, Some((mt.line, mt.start)));
    if let Some((v, d)) = wb.active_text() {
        let a = d.doc.lc_to_pos(mt.line, mt.start);
        let b = d.doc.lc_to_pos(mt.line, mt.end);
        v.set_sels(vec![crate::text::Sel::new(a, b)], &d.doc);
        v.reveal_center = true;
    }
    wb.focus = Focus::Sidebar;
}

pub fn drag(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let n = rows(wb).len();
    match k.keysym {
        Keysym::DOWN if wb.search.focus == 0 && !k.mods.ctrl && n > 0 => {
            wb.search.selected = (wb.search.selected + 1).min(n - 1);
            return true;
        }
        Keysym::UP if wb.search.focus == 0 && !k.mods.ctrl => {
            wb.search.selected = wb.search.selected.saturating_sub(1);
            return true;
        }
        Keysym::TAB | Keysym::ISO_LEFT_TAB => {
            let back = k.mods.shift || k.keysym == Keysym::ISO_LEFT_TAB;
            let order: Vec<usize> = [0usize, 1, 2, 3]
                .into_iter()
                .filter(|i| {
                    *i == 0
                        || (*i == 1 && wb.search.replace_visible)
                        || (*i >= 2 && wb.search.show_details)
                })
                .collect();
            let pos = order
                .iter()
                .position(|x| *x == wb.search.focus)
                .unwrap_or(0);
            let next = if back {
                (pos + order.len() - 1) % order.len()
            } else {
                (pos + 1) % order.len()
            };
            wb.search.focus = order[next];
            return true;
        }
        _ => {}
    }
    if k.mods.alt && !k.mods.ctrl {
        match k.keysym.letter() {
            Some('c') => wb.search.opts.case_sensitive = !wb.search.opts.case_sensitive,
            Some('w') => wb.search.opts.whole_word = !wb.search.opts.whole_word,
            Some('r') => wb.search.opts.regex = !wb.search.opts.regex,
            Some('p') => wb.search.opts.preserve_case = !wb.search.opts.preserve_case,
            _ => return false,
        }
        start(wb);
        return true;
    }
    if k.keysym.is_enter() && wb.search.focus == 1 && k.mods.ctrl && k.mods.alt {
        replace_all(wb, cx, false);
        return true;
    }
    // Enter on a selected result opens it.
    if k.keysym.is_enter() && wb.search.focus == 0 && k.mods.ctrl {
        let all = rows(wb);
        if let Some((fi, Some(mi))) = all.get(wb.search.selected).copied() {
            open_match(wb, cx, fi, mi);
        }
        return true;
    }
    if k.mods.ctrl
        && matches!(
            k.keysym.letter(),
            Some('p' | 'b' | 'j' | 'q' | 'w' | 's' | 'n' | 'o')
        )
    {
        return false;
    }
    match field(wb).key(cx, k) {
        Outcome::Submit => {
            start(wb);
            true
        }
        Outcome::Cancel => {
            wb.focus = Focus::Editor;
            true
        }
        Outcome::Changed => {
            if wb.search.focus != 1 {
                start(wb);
            }
            true
        }
        Outcome::Moved => true,
        Outcome::Ignored => false,
    }
}

fn replace_all(wb: &mut Workbench, cx: &mut Cx<'_>, only: bool) {
    let _ = only;
    let Ok(re) = find::build(&wb.search.query.text, &opts_for(wb)) else {
        return;
    };
    let with = wb.search.replace.text.clone();
    let files: Vec<PathBuf> = wb.search.results.iter().map(|f| f.path.clone()).collect();
    replace_files(wb, cx, &re, &with, files);
}

fn replace_files(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    re: &regex::Regex,
    with: &str,
    files: Vec<PathBuf>,
) {
    let regex_mode = wb.search.opts.regex;
    let mut total = 0;
    let mut errors = Vec::new();
    for path in &files {
        // Open documents are changed in the editor, others on disk.
        let open = wb
            .docs
            .iter()
            .find(|(_, d)| d.doc.path.as_ref() == Some(path))
            .map(|(id, _)| *id);
        if let Some(id) = open {
            if let Some(d) = wb.docs.get_mut(&id) {
                let matches = find::find_all(&d.doc, re, 1_000_000);
                let opts = wb.search.opts.clone();
                let changes: Vec<crate::text::Change> = matches
                    .iter()
                    .map(|(a, b)| {
                        let m = d.doc.slice(*a, *b);
                        crate::text::Change::new(*a, *b, find::replacement(re, &m, with, &opts))
                    })
                    .collect();
                total += changes.len();
                let s = vec![crate::text::Sel::caret(0)];
                d.doc.apply(changes, &s, &s, crate::text::EditKind::Other);
            }
            crate::wb::editor_input::after_change(wb, cx, id);
        } else {
            match svc::replace_in_file(path, re, with, regex_mode) {
                Ok(n) => total += n,
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
    }
    wb.status_message(tr!(
        "{n} Vorkommen in {f} Dateien ersetzt",
        n = total,
        f = files.len()
    ));
    if !errors.is_empty() {
        wb.error(errors.join("\n"));
    }
    start(wb);
}

pub fn command(wb: &mut Workbench, cx: &mut Cx<'_>, cmd: &str, a: Option<String>) {
    match cmd {
        "search.collapseAll" => {
            let all = wb.search.results.iter().all(|f| f.collapsed);
            for f in &mut wb.search.results {
                f.collapsed = !all;
            }
        }
        "search.clear" => {
            wb.search.query.set("");
            wb.search.results.clear();
        }
        "search.refresh" => start(wb),
        "search.dismissFile" => {
            if let Some(i) = a.and_then(|s| s.parse::<usize>().ok()) {
                if i < wb.search.results.len() {
                    wb.search.results.remove(i);
                }
            }
        }
        "search.replaceFile" => {
            if let Some(i) = a.and_then(|s| s.parse::<usize>().ok()) {
                if let (Some(f), Ok(re)) = (
                    wb.search.results.get(i).cloned(),
                    find::build(&wb.search.query.text, &opts_for(wb)),
                ) {
                    let with = wb.search.replace.text.clone();
                    replace_files(wb, cx, &re, &with, vec![f.path]);
                }
            }
        }
        _ => {}
    }
}

/// Quick text search inside the quick input (`%`).
pub fn quick_text(wb: &mut Workbench, q: &str) -> Vec<Item> {
    if q.len() < 2 {
        return Vec::new();
    }
    // Search the open documents synchronously; the workspace goes through
    // the search view.
    let mut out = Vec::new();
    let opts = FindOptions::default();
    let Ok(re) = find::build(q, &opts) else {
        return out;
    };
    for d in wb.docs.values() {
        let Some(path) = d.doc.path.clone() else {
            continue;
        };
        for (a, _) in find::find_all(&d.doc, &re, 50) {
            let (l, c) = d.doc.pos_to_lc(a);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(Item {
                icon: Some(file_icon(&name)),
                label: d.doc.line(l).trim().chars().take(120).collect(),
                description: format!("{name}:{}", l + 1),
                cmd: format!("quickopen.open|{}:{}:{}", path.display(), l + 1, c + 1),
                ..Item::default()
            });
        }
    }
    out.truncate(200);
    out
}
