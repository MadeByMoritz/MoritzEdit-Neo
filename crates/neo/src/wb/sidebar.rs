// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Activity bar and side bar: explorer with open editors, outline and
//! timeline; the other views live in their own modules.

use std::path::{Path, PathBuf};

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, Modifiers, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::widget::PaintCx;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::wb::draw::{self, label, line_text};
use crate::wb::explorer::{EditKind, Section};
use crate::wb::field::Outcome;
use crate::wb::{overlay, Content, Focus, View, Workbench};

/// Items of the activity bar: (view or command, icon, title).
fn activity_items() -> Vec<(&'static str, &'static str, String)> {
    vec![
        (
            "explorer",
            "files",
            tr("Explorer (Strg+Umschalt+E)").to_owned(),
        ),
        ("search", "search", tr("Suche (Strg+Umschalt+F)").to_owned()),
        (
            "scm",
            "scm",
            tr("Quellcodeverwaltung (Strg+Umschalt+G)").to_owned(),
        ),
        (
            "debug",
            "debug",
            tr("Ausführen und Debuggen (Strg+Umschalt+D)").to_owned(),
        ),
        (
            "dual",
            "dual",
            tr("Zwei-Ordner-Ansicht (Strg+Alt+M)").to_owned(),
        ),
    ]
}

fn item_rect(wb: &Workbench, i: usize) -> Rect {
    let a = wb.regions.activity;
    Rect::new(a.x, a.y + i as f32 * 48.0, a.w, 48.0)
}

fn gear_rect(wb: &Workbench) -> Rect {
    let a = wb.regions.activity;
    Rect::new(a.x, a.bottom() - 48.0, a.w, 48.0)
}

fn view_key(v: View) -> &'static str {
    match v {
        View::Explorer => "explorer",
        View::Search => "search",
        View::Scm => "scm",
        View::Debug => "debug",
    }
}

pub fn paint_activity(wb: &mut Workbench, p: &mut Painter<'_>) {
    let a = wb.regions.activity;
    if a.w <= 0.0 {
        return;
    }
    let c = wb.colors.clone();
    draw::rect(p, a, c.activity_bg);
    let edge = if wb.sidebar_right {
        a.x
    } else {
        a.right() - 1.0
    };
    draw::vline(p, edge, a.y, a.h, c.border);
    let dual_open = wb.groups.iter().any(|g| {
        g.active_tab()
            .is_some_and(|t| matches!(t.content, Content::Dual(_)))
    });
    for (i, (key, icon, _)) in activity_items().iter().enumerate() {
        let r = item_rect(wb, i);
        let active = if *key == "dual" {
            dual_open
        } else {
            wb.sidebar_visible && view_key(wb.view) == *key
        };
        let hovered = r.contains(wb.pointer);
        let color = if active || hovered {
            c.activity_fg
        } else {
            c.activity_inactive
        };
        if active {
            draw::glass(
                p,
                Rect::new(r.x + 6.0, r.y + 5.0, r.w - 12.0, r.h - 10.0),
                true,
                wb.window_active,
                &c,
            );
        } else if hovered {
            draw::hover_row(
                p,
                Rect::new(r.x + 6.0, r.y + 5.0, r.w - 12.0, r.h - 10.0),
                &c,
            );
        }
        let ir = Rect::new(r.x + (r.w - 24.0) / 2.0, r.y + 12.0, 24.0, 24.0);
        draw::icon(p, ir, icon, color);
        if *key == "scm" {
            let n = wb.git.status.files.iter().filter(|f| f.work != '!').count();
            if n > 0 {
                draw::badge(p, Point::new(r.x + 34.0, r.y + 34.0), n, &c);
            }
        }
        if *key == "debug" && wb.debug.session_active() {
            draw::rect(p, Rect::new(r.x + 30.0, r.y + 30.0, 8.0, 8.0), c.success);
        }
    }
    let g = gear_rect(wb);
    let hovered = g.contains(wb.pointer);
    let ir = Rect::new(g.x + (g.w - 24.0) / 2.0, g.y + 12.0, 24.0, 24.0);
    draw::icon(
        p,
        ir,
        "gear",
        if hovered {
            c.activity_fg
        } else {
            c.activity_inactive
        },
    );
}

pub fn activity_press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, button: MouseButton) {
    if gear_rect(wb).contains(pos) {
        let items = vec![
            (
                tr("Befehlspalette …").to_owned(),
                "workbench.action.showCommands".to_owned(),
            ),
            (String::new(), String::new()),
            (
                tr("Einstellungen").to_owned(),
                "workbench.action.openSettings".to_owned(),
            ),
            (
                tr("Tastenkombinationen").to_owned(),
                "workbench.action.openGlobalKeybindings".to_owned(),
            ),
            (
                tr("Benutzer-Snippets").to_owned(),
                "workbench.action.openSnippets".to_owned(),
            ),
            (
                tr("Aufgaben").to_owned(),
                "workbench.action.tasks.configureTaskRunner".to_owned(),
            ),
            (String::new(), String::new()),
            (
                tr("Farbdesign").to_owned(),
                "workbench.action.selectTheme".to_owned(),
            ),
            (
                tr("Anzeigesprache wechseln (Deutsch/English)").to_owned(),
                "moritzedit.changeLanguage".to_owned(),
            ),
            (String::new(), String::new()),
            (
                tr("Info").to_owned(),
                "workbench.action.showAbout".to_owned(),
            ),
        ];
        overlay::open_context(wb, Point::new(pos.x + 8.0, pos.y - 280.0), items);
        return;
    }
    for (i, (key, _, _)) in activity_items().iter().enumerate() {
        if item_rect(wb, i).contains(pos) {
            if button == MouseButton::Right {
                return;
            }
            let cmd = match *key {
                "explorer" => "workbench.view.explorer",
                "search" => "workbench.view.search",
                "scm" => "workbench.view.scm",
                "debug" => "workbench.view.debug",
                _ => "moritzedit.dualPane.toggle",
            };
            // Clicking the active view hides the side bar, like VS Code.
            if *key != "dual" && wb.sidebar_visible && view_key(wb.view) == *key {
                wb.sidebar_visible = false;
            } else {
                wb.run(cx, cmd, None);
            }
            return;
        }
    }
}

pub fn tooltip(wb: &Workbench, pos: Point) -> Option<(String, Point)> {
    if !wb.regions.activity.contains(pos) {
        return None;
    }
    for (i, (_, _, title)) in activity_items().into_iter().enumerate() {
        let r = item_rect(wb, i);
        if r.contains(pos) {
            return Some((title, Point::new(r.right() + 4.0, r.y + 12.0)));
        }
    }
    if gear_rect(wb).contains(pos) {
        let r = gear_rect(wb);
        return Some((
            tr("Verwalten").to_owned(),
            Point::new(r.right() + 4.0, r.y + 12.0),
        ));
    }
    None
}

/// Header of the side bar with the view title.
fn header(wb: &mut Workbench, p: &mut Painter<'_>, title: &str) -> Rect {
    let s = wb.regions.sidebar;
    let r = Rect::new(s.x, s.y, s.w, wb.m.header_h);
    let c = wb.colors.clone();
    label(
        p,
        Rect::new(r.x + 16.0, r.y + 2.0, r.w - 60.0, r.h),
        title,
        wb.m.title,
        c.foreground,
    );
    r
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx) {
    let s = wb.regions.sidebar;
    if s.w <= 0.0 {
        return;
    }
    let c = wb.colors.clone();
    draw::rect(p, s, c.sidebar_bg);
    let border_x = if wb.sidebar_right {
        s.x
    } else {
        s.right() - 1.0
    };
    draw::vline(p, border_x, s.y, s.h, c.border);
    p.push_clip(s);
    match wb.view {
        View::Explorer => {
            header(wb, p, tr("Explorer"));
            paint_explorer(wb, p, pcx);
        }
        View::Search => {
            header(wb, p, tr("Suche"));
            crate::wb::search::paint(wb, p);
        }
        View::Scm => {
            header(wb, p, tr("Quellcodeverwaltung"));
            crate::wb::scm::paint(wb, p);
        }
        View::Debug => {
            header(wb, p, tr("Ausführen und Debuggen"));
            crate::wb::lsp_ui::paint_debug_view(wb, p);
        }
    }
    p.pop_clip();
}

/// Layout of the explorer sections: (section, header, body).
pub fn explorer_layout(wb: &Workbench) -> Vec<(Section, Rect, Rect)> {
    let s = wb.regions.sidebar;
    let top = s.y + wb.m.header_h;
    let hh = 22.0;
    let mut sections = Vec::new();
    if wb.settings.bool("explorer.openEditors.visible") {
        sections.push(Section::OpenEditors);
    }
    sections.push(Section::Folders);
    sections.push(Section::Outline);
    sections.push(Section::Timeline);
    let avail = s.bottom() - top - hh * sections.len() as f32;
    // Fixed shares: open editors and outline/timeline get a part when
    // expanded, the folders the rest.
    let mut heights = Vec::new();
    let mut used = 0.0;
    for sec in &sections {
        let h = if wb.explorer.section_collapsed(*sec)
            || (*sec == Section::Outline || *sec == Section::Timeline)
                && !wb.explorer.collapsed.contains(&(*sec as u8 | 0x80))
        {
            0.0
        } else {
            match sec {
                Section::OpenEditors => {
                    let n: usize = wb.groups.iter().map(|g| g.tabs.len()).sum();
                    (n.min(9) as f32 * 22.0).min(avail * 0.3)
                }
                Section::Outline | Section::Timeline => avail * 0.3,
                Section::Folders => -1.0,
            }
        };
        if h > 0.0 {
            used += h;
        }
        heights.push(h);
    }
    let mut y = top;
    let mut out = Vec::new();
    for (sec, h) in sections.into_iter().zip(heights) {
        let h = if h < 0.0 {
            if wb.explorer.section_collapsed(Section::Folders) {
                0.0
            } else {
                (avail - used).max(0.0)
            }
        } else {
            h
        };
        let head = Rect::new(s.x, y, s.w, hh);
        let body = Rect::new(s.x, y + hh, s.w, h);
        y += hh + h;
        out.push((sec, head, body));
    }
    // Sections below an expanding folder section go to the bottom.
    out
}

fn section_title(wb: &Workbench, s: Section) -> String {
    match s {
        Section::OpenEditors => tr("Geöffnete Editoren").to_uppercase(),
        Section::Folders => wb
            .folder()
            .map(|f| {
                if wb.folders.len() > 1 {
                    tr("Unbenannt (Arbeitsbereich)").to_uppercase()
                } else {
                    f.file_name()
                        .map(|n| n.to_string_lossy().to_uppercase())
                        .unwrap_or_default()
                }
            })
            .unwrap_or_else(|| tr("Kein Ordner geöffnet").to_uppercase()),
        Section::Outline => tr("Gliederung").to_uppercase(),
        Section::Timeline => tr("Zeitachse").to_uppercase(),
    }
}

/// Is a section expanded (outline and timeline start collapsed)?
pub fn expanded(wb: &Workbench, s: Section) -> bool {
    match s {
        Section::Outline | Section::Timeline => {
            wb.explorer.collapsed.contains(&(s as u8 | 0x80)) && !wb.explorer.section_collapsed(s)
        }
        _ => !wb.explorer.section_collapsed(s),
    }
}

fn toggle_section(wb: &mut Workbench, s: Section) {
    match s {
        Section::Outline | Section::Timeline => {
            let key = s as u8 | 0x80;
            if !wb.explorer.collapsed.remove(&key) {
                wb.explorer.collapsed.insert(key);
                wb.explorer.collapsed.remove(&(s as u8));
            }
            if s == Section::Timeline {
                crate::wb::scm::load_timeline(wb);
            }
        }
        _ => wb.explorer.toggle_section(s),
    }
}

fn folder_actions(head: Rect) -> [(Rect, &'static str, &'static str); 4] {
    let x = head.right() - 4.0 - 22.0 * 4.0;
    let r = |i: f32| Rect::new(x + i * 22.0, head.y, 22.0, head.h);
    [
        (r(0.0), "new-file", "explorer.newFile"),
        (r(1.0), "new-folder", "explorer.newFolder"),
        (
            r(2.0),
            "refresh",
            "workbench.files.action.refreshFilesExplorer",
        ),
        (
            r(3.0),
            "collapse-all",
            "workbench.files.action.collapseExplorerFolders",
        ),
    ]
}

fn paint_explorer(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx) {
    let c = wb.colors.clone();
    let m = wb.m;
    let s = wb.regions.sidebar;
    let layout = explorer_layout(wb);
    if wb.folders.is_empty() {
        let top = s.y + m.header_h;
        let text = tr("Es wurde noch kein Ordner geöffnet.");
        label(
            p,
            Rect::new(s.x + 20.0, top + 10.0, s.w - 40.0, 22.0),
            text,
            m.ui,
            c.foreground,
        );
        let b = Rect::new(s.x + 20.0, top + 44.0, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b,
            tr("Ordner öffnen"),
            true,
            b.contains(wb.pointer),
            &c,
            m.ui,
        );
        let b2 = Rect::new(s.x + 20.0, top + 82.0, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b2,
            tr("Zwei-Ordner-Ansicht"),
            false,
            b2.contains(wb.pointer),
            &c,
            m.ui,
        );
        let t2 = tr("Ein geöffneter Ordner zeigt seine Dateien hier, mit Git, Suche und Aufgaben.");
        label(
            p,
            Rect::new(s.x + 20.0, top + 120.0, s.w - 40.0, 22.0),
            t2,
            m.ui_small,
            c.foreground_dim,
        );
        return;
    }
    let focused = wb.focus == Focus::Sidebar && pcx.window_active;
    for (sec, head, body) in layout {
        let hovered_head = head.contains(wb.pointer);
        draw::header_bar(p, head, &c);
        let open = expanded(wb, sec);
        draw::icon16(
            p,
            Rect::new(head.x + 2.0, head.y, 16.0, head.h),
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            c.foreground,
        );
        label(
            p,
            Rect::new(head.x + 20.0, head.y, head.w - 120.0, head.h),
            &section_title(wb, sec),
            m.ui_small.with_bold(),
            c.foreground,
        );
        if sec == Section::Folders && (hovered_head || wb.regions.sidebar.contains(wb.pointer)) {
            for (r, icon, _) in folder_actions(head) {
                draw::tool(p, r, icon, r.contains(wb.pointer), false, &c);
            }
        }
        if !open || body.h <= 0.0 {
            continue;
        }
        p.push_clip(body);
        match sec {
            Section::Folders => paint_tree(wb, p, body, focused),
            Section::OpenEditors => paint_open_editors(wb, p, body),
            Section::Outline => crate::wb::lsp_ui::paint_outline(wb, p, body),
            Section::Timeline => crate::wb::scm::paint_timeline(wb, p, body),
        }
        p.pop_clip();
    }
}

trait Bold {
    fn with_bold(self) -> Self;
}

impl Bold for orbit_kit::text::FontSpec {
    fn with_bold(self) -> Self {
        orbit_kit::text::FontSpec::ui_semibold(self.size)
    }
}

fn paint_open_editors(wb: &mut Workbench, p: &mut Painter<'_>, body: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let mut y = body.y - wb.explorer.open_scroll;
    let rows: Vec<(usize, usize, String, bool, bool)> = wb
        .groups
        .iter()
        .enumerate()
        .flat_map(|(gi, g)| {
            g.tabs
                .iter()
                .enumerate()
                .map(move |(ti, t)| (gi, ti, t, g.active == ti))
        })
        .map(|(gi, ti, t, active)| {
            let dirty = match &t.content {
                Content::Text(v) => wb.docs.get(&v.doc).is_some_and(|d| d.doc.is_dirty()),
                _ => false,
            };
            (
                gi,
                ti,
                crate::wb::tabs::title_of(wb, t),
                active && gi == wb.active_group,
                dirty,
            )
        })
        .collect();
    for (_, _, title, active, dirty) in rows {
        let r = Rect::new(body.x, y, body.w, m.row_h);
        if active {
            draw::rect(p, r, c.list_inactive);
        } else if r.contains(wb.pointer) {
            draw::rect(p, r, c.list_hover);
        }
        if dirty {
            draw::icon(
                p,
                Rect::new(r.x + 8.0, r.y + 6.0, 10.0, 10.0),
                "dot",
                c.foreground,
            );
        }
        let (icon, color) = file_icon(&title);
        draw::icon16(p, Rect::new(r.x + 22.0, r.y, 16.0, r.h), icon, color);
        label(
            p,
            Rect::new(r.x + 42.0, r.y, r.w - 50.0, r.h),
            &title,
            m.ui,
            c.foreground,
        );
        y += m.row_h;
    }
}

fn paint_tree(wb: &mut Workbench, p: &mut Painter<'_>, body: Rect, focused: bool) {
    let c = wb.colors.clone();
    let m = wb.m;
    let indent = wb.settings.num("workbench.tree.indent").max(4.0) as f32;
    let rh = m.row_h;
    let total = wb.explorer.rows.len() as f32 * rh;
    wb.explorer.scroll = wb
        .explorer
        .scroll
        .clamp(0.0, (total - body.h + rh).max(0.0));
    let first = (wb.explorer.scroll / rh) as usize;
    let count = (body.h / rh) as usize + 2;
    let active_path = wb.active_path();
    let decorations = wb.settings.bool("explorer.decorations.colors");
    let badges = wb.settings.bool("explorer.decorations.badges");
    let guides = wb.settings.str("workbench.tree.renderIndentGuides");
    let hover_tree = body.contains(wb.pointer);
    let edit = wb.explorer.edit.clone();
    let mut edit_row_drawn = false;
    for i in first..(first + count).min(wb.explorer.rows.len()) {
        let row = wb.explorer.rows[i].clone();
        let y = body.y + i as f32 * rh - wb.explorer.scroll;
        let r = Rect::new(body.x, y, body.w, rh);
        let selected = wb.explorer.selected.contains(&row.path);
        let is_focus = i == wb.explorer.focus;
        let rr = Rect::new(r.x + 4.0, r.y + 1.0, r.w - 8.0, r.h - 2.0);
        if selected {
            draw::glass(p, rr, focused, wb.window_active, &c);
        } else if r.contains(wb.pointer) {
            draw::hover_row(p, rr, &c);
        }
        if wb.explorer.drop_target.as_ref() == Some(&row.path) {
            draw::rect(p, r, c.accent.with_alpha(0x30));
        }
        if is_focus && focused && !selected {
            draw::outline(p, rr, 4.0, c.list_focus_outline.with_alpha(0x90));
        }
        if active_path.as_ref() == Some(&row.path) && !selected {
            draw::rect(p, Rect::new(r.x, r.y, 2.0, r.h), c.accent.with_alpha(0x90));
        }
        let x0 = body.x + 8.0 + row.depth as f32 * indent;
        if guides == "always" || (guides == "onHover" && hover_tree) {
            for d in 0..row.depth {
                draw::vline(
                    p,
                    body.x + 8.0 + d as f32 * indent + 7.0,
                    y,
                    rh,
                    c.tree_guide,
                );
            }
        }
        if row.is_dir {
            draw::icon16(
                p,
                Rect::new(x0, y, 16.0, rh),
                if row.expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                c.foreground_dim,
            );
        }
        let icon_x = x0 + 18.0;
        let (icon, mut icolor) = if row.is_dir {
            (
                if row.expanded {
                    "folder-open"
                } else {
                    "folder"
                },
                c.folder,
            )
        } else {
            file_icon(&row.label)
        };
        // Git and problem decorations.
        let mut text_color = if selected && focused {
            c.list_active_fg
        } else {
            c.foreground
        };
        let mut badge: Option<(String, orbit_kit::theme::Rgba)> = None;
        let letter = if row.is_dir {
            wb.git.folder_letter(&row.path)
        } else {
            wb.git.file(&row.path).map(|f| f.letter())
        };
        if let Some(l) = letter {
            let col = match l {
                'M' => c.git_modified,
                'A' | 'U' | '?' => c.git_added,
                'D' => c.git_deleted,
                '!' => c.git_conflict,
                _ => c.foreground,
            };
            if decorations {
                text_color = if l == '!' && wb.git.file(&row.path).is_some_and(|f| f.work == '!') {
                    c.git_ignored
                } else {
                    col
                };
            }
            if badges && !row.is_dir {
                badge = Some((l.to_string(), col));
            } else if row.is_dir && decorations {
                badge = Some(("•".into(), col));
            }
        }
        let errors = problem_count(wb, &row.path, row.is_dir);
        if errors > 0 && decorations {
            text_color = c.error;
            if !row.is_dir && badges {
                badge = Some((errors.to_string(), c.error));
            }
        }
        if row.is_dir {
            icolor = c.folder;
        }
        draw::icon16(p, Rect::new(icon_x, y, 16.0, rh), icon, icolor);
        let tx = icon_x + 22.0;
        if let Some(e) = edit
            .as_ref()
            .filter(|e| e.kind == EditKind::Rename && e.path == row.path)
        {
            let ir = Rect::new(
                tx - 2.0,
                y + 1.0,
                (body.right() - tx - 4.0).max(40.0),
                rh - 2.0,
            );
            let sel = e.input.selection();
            draw::input(
                p,
                ir,
                &e.input.text,
                "",
                Some(e.input.caret),
                Some(sel),
                true,
                &c,
                m.ui,
            );
            edit_row_drawn = true;
        } else {
            let bw = if badge.is_some() { 24.0 } else { 0.0 };
            line_text(
                p,
                tx,
                y,
                rh,
                Rect::new(tx, y, (body.right() - tx - bw - 4.0).max(0.0), rh),
                &row.label,
                m.ui,
                text_color,
            );
        }
        if let Some((b, col)) = badge {
            draw::label_end(
                p,
                Rect::new(body.right() - 28.0, y, 20.0, rh),
                &b,
                m.ui_small,
                col,
            );
        }
        // New file or folder box right below its folder.
        if let Some(e) = edit
            .as_ref()
            .filter(|e| e.kind != EditKind::Rename && e.path == row.path && row.expanded)
        {
            let _ = e;
        }
    }
    // The input for a new file or folder shows as the first row of its
    // folder.
    if let Some(e) = edit.filter(|e| e.kind != EditKind::Rename) {
        let idx = wb.explorer.rows.iter().position(|r| r.path == e.path);
        let (depth, after) = match idx {
            Some(i) => (wb.explorer.rows[i].depth + 1, i + 1),
            None => (0, 0),
        };
        let y = body.y + after as f32 * rh - wb.explorer.scroll;
        let x0 = body.x + 8.0 + depth as f32 * indent + 18.0;
        let r = Rect::new(body.x, y, body.w, rh);
        draw::rect(p, r, c.sidebar_bg);
        draw::icon16(
            p,
            Rect::new(x0, y, 16.0, rh),
            if e.kind == EditKind::NewFolder {
                "folder"
            } else {
                "file"
            },
            c.foreground_dim,
        );
        let ir = Rect::new(
            x0 + 20.0,
            y + 1.0,
            (body.right() - x0 - 26.0).max(40.0),
            rh - 2.0,
        );
        let sel = e.input.selection();
        draw::input(
            p,
            ir,
            &e.input.text,
            "",
            Some(e.input.caret),
            Some(sel),
            true,
            &c,
            m.ui,
        );
        let _ = edit_row_drawn;
    }
    // Scroll shadow.
    if wb.explorer.scroll > 0.0 {
        draw::rect(
            p,
            Rect::new(body.x, body.y, body.w, 3.0),
            c.scrollbar_shadow,
        );
    }
    if total > body.h {
        let h = (body.h * body.h / total).max(20.0);
        let y =
            body.y + (body.h - h) * (wb.explorer.scroll / (total - body.h + rh).max(1.0)).min(1.0);
        if hover_tree {
            draw::rect(p, Rect::new(body.right() - 10.0, y, 10.0, h), c.scrollbar);
        }
    }
}

fn problem_count(wb: &Workbench, path: &Path, is_dir: bool) -> usize {
    let mut n = 0;
    for d in wb.docs.values() {
        let Some(p) = &d.doc.path else { continue };
        let hit = if is_dir {
            p.starts_with(path)
        } else {
            p == path
        };
        if hit {
            n += d.diags.iter().filter(|x| x.severity == 1).count();
        }
    }
    n + wb.lsp_ui_problems(path, is_dir)
}

// --- input ------------------------------------------------------------

fn tree_row_at(wb: &Workbench, pos: Point) -> Option<usize> {
    let (_, _, body) = explorer_layout(wb)
        .into_iter()
        .find(|(s, _, _)| *s == Section::Folders)?;
    if !body.contains(pos) {
        return None;
    }
    let i = ((pos.y - body.y + wb.explorer.scroll) / wb.m.row_h) as usize;
    (i < wb.explorer.rows.len()).then_some(i)
}

pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    pos: Point,
    button: MouseButton,
    clicks: u32,
    mods: Modifiers,
) {
    match wb.view {
        View::Explorer => {}
        View::Search => return crate::wb::search::press(wb, cx, pos, button, clicks),
        View::Scm => return crate::wb::scm::press(wb, cx, pos, button, clicks),
        View::Debug => return crate::wb::lsp_ui::press_debug_view(wb, cx, pos, button, clicks),
    }
    let s = wb.regions.sidebar;
    if wb.folders.is_empty() {
        let top = s.y + wb.m.header_h;
        if Rect::new(s.x + 20.0, top + 44.0, s.w - 40.0, 28.0).contains(pos) {
            wb.run(cx, "workbench.action.files.openFolder", None);
        } else if Rect::new(s.x + 20.0, top + 82.0, s.w - 40.0, 28.0).contains(pos) {
            wb.run(cx, "moritzedit.dualPane.toggle", None);
        }
        return;
    }
    // Finish an inline edit when clicking elsewhere.
    if wb.explorer.edit.is_some() {
        crate::wb::files::finish_inline(wb, cx, true);
    }
    for (sec, head, body) in explorer_layout(wb) {
        if head.contains(pos) {
            if sec == Section::Folders {
                for (r, _, cmd) in folder_actions(head) {
                    if r.contains(pos) {
                        wb.run(cx, cmd, None);
                        return;
                    }
                }
            }
            toggle_section(wb, sec);
            return;
        }
        if !body.contains(pos) {
            continue;
        }
        match sec {
            Section::OpenEditors => {
                let i = ((pos.y - body.y + wb.explorer.open_scroll) / wb.m.row_h) as usize;
                let mut k = 0;
                for gi in 0..wb.groups.len() {
                    for ti in 0..wb.groups[gi].tabs.len() {
                        if k == i {
                            wb.active_group = gi;
                            wb.groups[gi].active = ti;
                            wb.groups[gi].touch();
                            wb.focus = Focus::Editor;
                            return;
                        }
                        k += 1;
                    }
                }
            }
            Section::Outline => crate::wb::lsp_ui::press_outline(wb, cx, pos, body),
            Section::Timeline => crate::wb::scm::press_timeline(wb, cx, pos, body),
            Section::Folders => {
                let Some(i) = tree_row_at(wb, pos) else {
                    wb.explorer.selected.clear();
                    if button == MouseButton::Right {
                        explorer_menu(wb, pos, None);
                    }
                    return;
                };
                let row = wb.explorer.rows[i].clone();
                if button == MouseButton::Right {
                    if !wb.explorer.selected.contains(&row.path) {
                        wb.explorer.selected = vec![row.path.clone()];
                    }
                    wb.explorer.focus = i;
                    explorer_menu(wb, pos, Some(row.path.clone()));
                    return;
                }
                if mods.ctrl {
                    if let Some(k) = wb.explorer.selected.iter().position(|p| *p == row.path) {
                        wb.explorer.selected.remove(k);
                    } else {
                        wb.explorer.selected.push(row.path.clone());
                    }
                    wb.explorer.focus = i;
                    return;
                }
                if mods.shift {
                    let (a, b) = (wb.explorer.focus.min(i), wb.explorer.focus.max(i));
                    wb.explorer.selected = wb.explorer.rows[a..=b]
                        .iter()
                        .map(|r| r.path.clone())
                        .collect();
                    return;
                }
                wb.explorer.focus = i;
                wb.explorer.selected = vec![row.path.clone()];
                wb.explorer.drag_from = Some((row.path.clone(), pos));
                if row.is_dir {
                    if clicks < 2 {
                        wb.explorer.toggle(&row.path);
                    }
                } else if wb.settings.str("workbench.list.openMode") == "singleClick" {
                    let preview = clicks < 2 && wb.settings.bool("workbench.editor.enablePreview");
                    crate::wb::files::open_path(wb, cx, &row.path, preview, None);
                    wb.focus = if clicks >= 2 {
                        Focus::Editor
                    } else {
                        Focus::Sidebar
                    };
                } else if clicks >= 2 {
                    // One click selects, a double click opens, as in a
                    // file manager.
                    crate::wb::files::open_path(wb, cx, &row.path, false, None);
                    wb.focus = Focus::Editor;
                } else {
                    wb.focus = Focus::Sidebar;
                }
            }
        }
        return;
    }
}

fn explorer_menu(wb: &mut Workbench, pos: Point, path: Option<PathBuf>) {
    let mut items: Vec<(String, String)> = vec![
        (tr("Neue Datei …").to_owned(), "explorer.newFile".to_owned()),
        (
            tr("Neuer Ordner …").to_owned(),
            "explorer.newFolder".to_owned(),
        ),
    ];
    if let Some(p) = &path {
        let ps = p.to_string_lossy().into_owned();
        items.push((String::new(), String::new()));
        if p.is_file() {
            items.push((
                tr("Zur Seite öffnen").to_owned(),
                format!("explorer.openToSide|{ps}"),
            ));
        }
        items.push((
            tr("Enthaltenden Ordner öffnen").to_owned(),
            format!("revealFileInOS|{ps}"),
        ));
        items.push((
            tr("In integriertem Terminal öffnen").to_owned(),
            format!("explorer.openInTerminal|{ps}"),
        ));
        items.push((
            tr("In Zwei-Ordner-Ansicht öffnen").to_owned(),
            format!("explorer.openInDual|{ps}"),
        ));
        items.push((String::new(), String::new()));
        if p.is_file() {
            items.push((
                tr("Für Vergleich auswählen").to_owned(),
                format!("explorer.selectForCompare|{ps}"),
            ));
            if wb.explorer.clipboard.is_some() || wb.state.recent_files.is_empty() || true {
                items.push((
                    tr("Mit Ausgewähltem vergleichen").to_owned(),
                    format!("explorer.compareSelected|{ps}"),
                ));
            }
            items.push((String::new(), String::new()));
        }
        items.push((tr("Ausschneiden").to_owned(), "explorer.cut".to_owned()));
        items.push((tr("Kopieren").to_owned(), "explorer.copy".to_owned()));
    }
    if wb.explorer.clipboard.is_some() {
        items.push((tr("Einfügen").to_owned(), "explorer.paste".to_owned()));
    }
    if let Some(p) = &path {
        let ps = p.to_string_lossy().into_owned();
        items.push((String::new(), String::new()));
        items.push((tr("Pfad kopieren").to_owned(), format!("copyFilePath|{ps}")));
        items.push((
            tr("Relativen Pfad kopieren").to_owned(),
            format!("copyRelativeFilePath|{ps}"),
        ));
        items.push((String::new(), String::new()));
        items.push((tr("Umbenennen …").to_owned(), "explorer.rename".to_owned()));
        items.push((tr("Löschen").to_owned(), "explorer.delete".to_owned()));
        if p.is_dir() {
            items.push((String::new(), String::new()));
            items.push((
                tr("In Ordner suchen …").to_owned(),
                format!("explorer.findInFolder|{ps}"),
            ));
        }
    }
    overlay::open_context(wb, pos, items);
}

pub fn drag(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    match wb.view {
        View::Explorer => {
            if let Some((from, start)) = wb.explorer.drag_from.clone() {
                if (pos.x - start.x).abs() + (pos.y - start.y).abs() > 6.0 {
                    let target = tree_row_at(wb, pos)
                        .map(|i| wb.explorer.rows[i].clone())
                        .map(|r| {
                            if r.is_dir {
                                r.path
                            } else {
                                r.path.parent().map(Path::to_path_buf).unwrap_or(r.path)
                            }
                        });
                    wb.explorer.drop_target = target.filter(|t| !t.starts_with(&from));
                    cx.request_paint();
                }
            }
        }
        View::Search => crate::wb::search::drag(wb, cx, pos),
        _ => {}
    }
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>, _pos: Point, _button: MouseButton) {
    let target = wb.explorer.drop_target.take();
    let from = wb.explorer.drag_from.take();
    if let (Some(target), Some(_)) = (target, from) {
        let items = wb.explorer.selection();
        crate::wb::files::move_into(wb, cx, items, target);
    }
}

pub fn scroll(wb: &mut Workbench, pos: Point, dy: f32) {
    match wb.view {
        View::Explorer => {
            for (sec, _, body) in explorer_layout(wb) {
                if body.contains(pos) {
                    match sec {
                        Section::Folders => wb.explorer.scroll = (wb.explorer.scroll - dy).max(0.0),
                        Section::Outline => {
                            wb.explorer.outline_scroll = (wb.explorer.outline_scroll - dy).max(0.0)
                        }
                        Section::Timeline => {
                            wb.explorer.timeline_scroll =
                                (wb.explorer.timeline_scroll - dy).max(0.0)
                        }
                        Section::OpenEditors => {
                            wb.explorer.open_scroll = (wb.explorer.open_scroll - dy).max(0.0)
                        }
                    }
                }
            }
        }
        View::Search => wb.search.scroll = (wb.search.scroll - dy).max(0.0),
        View::Scm => wb.scm.scroll = (wb.scm.scroll - dy).max(0.0),
        View::Debug => wb.debug.scroll = (wb.debug.scroll - dy).max(0.0),
    }
}

/// Keys for fields inside the side bar before bindings.
pub fn pre_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    match wb.view {
        View::Explorer => {
            if let Some(e) = wb.explorer.edit.as_mut() {
                match e.input.key(cx, k) {
                    Outcome::Submit => crate::wb::files::finish_inline(wb, cx, true),
                    Outcome::Cancel => wb.explorer.edit = None,
                    _ => {}
                }
                return true;
            }
            false
        }
        View::Search => crate::wb::search::key(wb, cx, k),
        View::Scm => crate::wb::scm::key(wb, cx, k),
        View::Debug => crate::wb::lsp_ui::debug_key(wb, cx, k),
    }
}

/// List navigation in the explorer.
pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    if wb.view != View::Explorer {
        return false;
    }
    let n = wb.explorer.rows.len();
    if n == 0 {
        return false;
    }
    let ex = &mut wb.explorer;
    ex.focus = ex.focus.min(n - 1);
    match k.keysym {
        Keysym::UP => ex.focus = ex.focus.saturating_sub(1),
        Keysym::DOWN => ex.focus = (ex.focus + 1).min(n - 1),
        Keysym::HOME => ex.focus = 0,
        Keysym::END => ex.focus = n - 1,
        Keysym::PAGE_UP => ex.focus = ex.focus.saturating_sub(15),
        Keysym::PAGE_DOWN => ex.focus = (ex.focus + 15).min(n - 1),
        Keysym::LEFT => {
            let row = ex.rows[ex.focus].clone();
            if row.is_dir && row.expanded {
                ex.toggle(&row.path);
            } else if let Some(parent) = row.path.parent() {
                if let Some(i) = ex.rows.iter().position(|r| r.path == parent) {
                    ex.focus = i;
                }
            }
        }
        Keysym::RIGHT => {
            let row = ex.rows[ex.focus].clone();
            if row.is_dir && !row.expanded {
                ex.toggle(&row.path);
            } else if row.is_dir {
                ex.focus = (ex.focus + 1).min(n - 1);
            }
        }
        Keysym::SPACE => {
            let row = ex.rows[ex.focus].clone();
            if row.is_dir {
                ex.toggle(&row.path);
            } else {
                crate::wb::files::open_path(wb, cx, &row.path, true, None);
                wb.focus = Focus::Sidebar;
            }
            return true;
        }
        s if s.is_enter() => {
            let row = ex.rows[ex.focus].clone();
            if row.is_dir {
                ex.toggle(&row.path);
            } else {
                crate::wb::files::open_path(wb, cx, &row.path, false, None);
                wb.focus = Focus::Editor;
            }
            return true;
        }
        Keysym::DELETE => {
            wb.run(cx, "explorer.delete", None);
            return true;
        }
        Keysym::ESCAPE => {
            ex.selected.clear();
            return true;
        }
        _ => {
            if k.keysym.0 == 0xffbf {
                // F2
                wb.run(cx, "explorer.rename", None);
                return true;
            }
            if k.mods.ctrl {
                match k.keysym.letter() {
                    Some('c') => wb.run(cx, "explorer.copy", None),
                    Some('x') => wb.run(cx, "explorer.cut", None),
                    Some('v') => wb.run(cx, "explorer.paste", None),
                    _ => return false,
                }
                return true;
            }
            // Type to jump to a name.
            if let Some(t) = &k.text {
                if let Some(ch) = t.chars().next().filter(|c| c.is_alphanumeric()) {
                    let ch = ch.to_lowercase().next().unwrap_or(ch);
                    let start = ex.focus + 1;
                    let found = (0..n)
                        .map(|i| (start + i) % n)
                        .find(|i| ex.rows[*i].label.to_lowercase().starts_with(ch));
                    if let Some(i) = found {
                        ex.focus = i;
                    }
                } else {
                    return false;
                }
            } else {
                return false;
            }
        }
    }
    let f = wb.explorer.focus;
    if let Some(r) = wb.explorer.rows.get(f) {
        wb.explorer.selected = vec![r.path.clone()];
    }
    ensure_visible(wb);
    true
}

pub fn ensure_visible(wb: &mut Workbench) {
    let Some((_, _, body)) = explorer_layout(wb)
        .into_iter()
        .find(|(s, _, _)| *s == Section::Folders)
    else {
        return;
    };
    let rh = wb.m.row_h;
    let y = wb.explorer.focus as f32 * rh;
    if y < wb.explorer.scroll {
        wb.explorer.scroll = y;
    } else if y + rh > wb.explorer.scroll + body.h {
        wb.explorer.scroll = y + rh - body.h;
    }
}
