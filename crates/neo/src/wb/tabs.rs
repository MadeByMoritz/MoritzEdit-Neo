// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Editor groups: tab bar, breadcrumbs and the area below them.

use std::path::Path;

use orbit_i18n::tr;
use orbit_kit::event::MouseButton;
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::widget::PaintCx;
use orbit_kit::Cx;

use crate::icons::file_icon;
use crate::wb::draw::{self, label, line_text};
use crate::wb::{overlay, Content, Focus, Tab, WbDrag, Workbench};

/// Title of a tab.
pub fn title_of(wb: &Workbench, t: &Tab) -> String {
    match &t.content {
        Content::Text(v) => wb
            .docs
            .get(&v.doc)
            .map(|d| d.doc.name())
            .unwrap_or_default(),
        Content::Welcome(_) => tr("Willkommen").to_owned(),
        Content::Settings(_) => tr("Einstellungen").to_owned(),
        Content::Keybindings(_) => tr("Tastenkombinationen").to_owned(),
        Content::Markdown(m) => {
            let name = wb
                .docs
                .get(&m.doc)
                .map(|d| d.doc.name())
                .unwrap_or_default();
            tr!("Vorschau {name}", name = name)
        }
        Content::Diff(d) => d.title.clone(),
        Content::Image(i) => i
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        Content::Dual(_) => tr("Zwei-Ordner").to_owned(),
    }
}

fn tab_icon(wb: &Workbench, t: &Tab) -> (&'static str, orbit_kit::theme::Rgba) {
    let c = &wb.colors;
    match &t.content {
        Content::Text(_) | Content::Image(_) => file_icon(&title_of(wb, t)),
        Content::Welcome(_) => ("star", c.accent),
        Content::Settings(_) | Content::Keybindings(_) => ("gear", c.foreground_dim),
        Content::Markdown(_) => ("open-preview", c.info),
        Content::Diff(_) => ("split", c.git_modified),
        Content::Dual(_) => ("dual", c.accent_soft),
    }
}

fn is_dirty(wb: &Workbench, t: &Tab) -> bool {
    match &t.content {
        Content::Text(v) => wb.docs.get(&v.doc).is_some_and(|d| d.doc.is_dirty()),
        _ => false,
    }
}

/// Rectangles of the tabs of a group, plus the actions area.
pub fn tab_rects(wb: &mut Workbench, p: Option<&mut Painter<'_>>, gi: usize) -> Vec<Rect> {
    let g = &wb.groups[gi];
    let bar = Rect::new(g.rect.x, g.rect.y, g.rect.w, wb.m.tab_h);
    let mut out = Vec::new();
    let mut x = bar.x - g.tab_scroll;
    let font = wb.m.ui;
    let titles: Vec<String> = g.tabs.iter().map(|t| title_of(wb, t)).collect();
    let sizing = wb.settings.str("workbench.editor.tabSizing");
    let mut measure = |s: &str| -> f32 {
        match &p {
            Some(_) => 0.0,
            None => s.chars().count() as f32 * 7.0,
        }
    };
    let _ = &mut measure;
    let mut painter = p;
    for title in titles {
        let tw = match painter.as_deref_mut() {
            Some(pp) => pp.measure(&title, font),
            None => title.chars().count() as f32 * 7.2,
        };
        let w = match sizing.as_str() {
            "fixed" => 160.0,
            "shrink" => (tw + 60.0).clamp(80.0, 220.0),
            _ => (tw + 64.0).max(80.0),
        };
        out.push(Rect::new(x, bar.y, w, bar.h));
        x += w;
    }
    out
}

fn actions_rects(wb: &Workbench, gi: usize) -> Vec<(Rect, &'static str, &'static str)> {
    let g = &wb.groups[gi];
    let y = g.rect.y;
    let right = g.rect.right();
    let mut v = vec![
        (
            Rect::new(right - 28.0, y + 6.0, 24.0, 24.0),
            "more",
            "tabs.more",
        ),
        (
            Rect::new(right - 54.0, y + 6.0, 24.0, 24.0),
            "split",
            "workbench.action.splitEditor",
        ),
    ];
    if let Some(t) = g.active_tab() {
        if let Content::Text(v2) = &t.content {
            let md = wb
                .docs
                .get(&v2.doc)
                .is_some_and(|d| d.doc.lang == "markdown");
            if md {
                v.push((
                    Rect::new(right - 80.0, y + 6.0, 24.0, 24.0),
                    "open-preview",
                    "markdown.showPreviewToSide",
                ));
            }
            let runnable = wb
                .docs
                .get(&v2.doc)
                .and_then(|d| d.doc.path.clone())
                .is_some_and(|p| crate::services::tasks::run_command_for(&p, "python3").is_some());
            if runnable {
                let x = if md { right - 106.0 } else { right - 80.0 };
                v.push((
                    Rect::new(x, y + 6.0, 24.0, 24.0),
                    "play",
                    "workbench.action.terminal.runActiveFile",
                ));
            }
        }
    }
    v
}

pub fn content_rect(wb: &Workbench, gi: usize) -> Rect {
    let g = &wb.groups[gi];
    let show_tabs = wb.settings.str("workbench.editor.showTabs") != "none";
    let top = if show_tabs { wb.m.tab_h } else { 0.0 };
    let crumbs = breadcrumbs_visible(wb, gi);
    let bc = if crumbs { 22.0 } else { 0.0 };
    Rect::new(
        g.rect.x,
        g.rect.y + top + bc,
        g.rect.w,
        (g.rect.h - top - bc).max(0.0),
    )
}

fn breadcrumbs_visible(wb: &Workbench, gi: usize) -> bool {
    wb.settings.bool("breadcrumbs.enabled")
        && !wb.zen
        && matches!(
            wb.groups[gi].active_tab().map(|t| &t.content),
            Some(Content::Text(_))
        )
}

pub fn paint_group(wb: &mut Workbench, p: &mut Painter<'_>, pcx: &PaintCx, gi: usize) {
    let c = wb.colors.clone();
    let m = wb.m;
    let g_rect = wb.groups[gi].rect;
    if g_rect.w <= 0.0 || g_rect.h <= 0.0 {
        return;
    }
    p.push_clip(g_rect);
    let show_tabs = wb.settings.str("workbench.editor.showTabs") != "none";
    let active_group = gi == wb.active_group;
    if show_tabs && !wb.groups[gi].tabs.is_empty() {
        let bar = Rect::new(g_rect.x, g_rect.y, g_rect.w, m.tab_h);
        draw::chrome(p, bar, &c, c.tab_bar);
        let rects = tab_rects(wb, Some(p), gi);
        let acts = actions_rects(wb, gi);
        let limit = acts.iter().map(|a| a.0.x).fold(g_rect.right(), f32::min) - 4.0;
        p.push_clip(Rect::new(bar.x, bar.y, (limit - bar.x).max(0.0), bar.h));
        let highlight_modified = wb.settings.bool("workbench.editor.highlightModifiedTabs");
        for (i, r) in rects.iter().enumerate() {
            let tab = &wb.groups[gi].tabs[i];
            let active = i == wb.groups[gi].active;
            let hovered = r.contains(wb.pointer);
            let shape = Rect::new(r.x + 2.0, r.y + 5.0, r.w - 3.0, r.h - 5.0);
            let face = if active { c.tab_active } else { c.tab_inactive };
            draw::orbit_tab(
                p,
                shape,
                active,
                hovered,
                active_group && wb.focus == Focus::Editor,
                &c,
                face,
            );
            let dirty = is_dirty(wb, tab);
            if dirty && highlight_modified {
                draw::rect(
                    p,
                    Rect::new(r.x + 6.0, r.y + 5.0, r.w - 12.0, 2.0),
                    c.git_modified,
                );
            }
            let (icon, icol) = tab_icon(wb, tab);
            draw::icon16(
                p,
                Rect::new(r.x + 10.0, r.y + 3.0, 16.0, r.h - 3.0),
                icon,
                icol,
            );
            let title = title_of(wb, tab);
            let fg = if active { c.tab_fg } else { c.tab_inactive_fg };
            let font = if tab.preview { m.ui_italic } else { m.ui };
            let diag_color = tab_problem_color(wb, tab);
            line_text(
                p,
                r.x + 32.0,
                r.y + 3.0,
                r.h - 3.0,
                Rect::new(r.x + 32.0, r.y, r.w - 60.0, r.h),
                &title,
                font,
                diag_color.unwrap_or(fg),
            );
            let close = Rect::new(r.right() - 28.0, r.y + 10.0, 20.0, 20.0);
            if tab.pinned {
                draw::icon16(p, close, "pin", fg);
            } else if close.contains(wb.pointer) {
                draw::round(p, close, 3.0, c.list_hover);
                draw::icon16(p, close, "close", c.foreground);
            } else if dirty {
                draw::icon(
                    p,
                    Rect::new(close.x + 5.0, close.y + 5.0, 10.0, 10.0),
                    "dot",
                    c.tab_modified,
                );
            } else if active || hovered {
                draw::icon16(p, close, "close", fg);
            }
        }
        // Drop indicator while dragging a tab.
        if let WbDrag::Tab { moved: true, .. } = wb.drag {
            if bar.contains(wb.pointer) {
                draw::vline(p, wb.pointer.x, bar.y, bar.h, c.accent);
            }
        }
        p.pop_clip();
        for (r, icon, _) in acts {
            draw::tool(p, r, icon, r.contains(wb.pointer), false, &c);
        }
    } else if !show_tabs {
        // nothing
    }
    let content = content_rect(wb, gi);
    if breadcrumbs_visible(wb, gi) {
        paint_breadcrumbs(
            wb,
            p,
            gi,
            Rect::new(content.x, content.y - 22.0, content.w, 22.0),
        );
    }
    let Some(kind) = wb.groups[gi]
        .active_tab()
        .map(|t| std::mem::discriminant(&t.content))
    else {
        paint_watermark(wb, p, g_rect);
        p.pop_clip();
        return;
    };
    let _ = kind;
    let is_text = matches!(
        wb.groups[gi].active_tab().map(|t| &t.content),
        Some(Content::Text(_))
    );
    if is_text {
        crate::wb::paint_editor::paint(wb, p, pcx, gi, content);
    } else {
        crate::wb::pages::paint(wb, p, pcx, gi, content);
    }
    if !active_group && wb.groups.len() > 1 {
        draw::rect(p, content, c.editor_bg.with_alpha(0x18));
    }
    p.pop_clip();
}

fn tab_problem_color(wb: &Workbench, t: &Tab) -> Option<orbit_kit::theme::Rgba> {
    if let Content::Text(v) = &t.content {
        let d = wb.docs.get(&v.doc)?;
        if d.diags.iter().any(|x| x.severity == 1) {
            return Some(wb.colors.error);
        }
        if d.diags.iter().any(|x| x.severity == 2) {
            return Some(wb.colors.warning);
        }
        let path = d.doc.path.as_ref()?;
        let f = wb.git.file(path)?;
        return Some(match f.letter() {
            'M' => wb.colors.git_modified,
            'U' | 'A' => wb.colors.git_added,
            _ => return None,
        });
    }
    None
}

fn paint_breadcrumbs(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, r: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    draw::rect(p, r, c.editor_bg);
    let Some(Content::Text(v)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let doc_id = v.doc;
    let head = v.primary_sel().head;
    let Some(d) = wb.docs.get(&doc_id) else {
        return;
    };
    let mut parts: Vec<String> = Vec::new();
    if let Some(path) = &d.doc.path {
        let rel = wb
            .folder()
            .and_then(|f| path.strip_prefix(f).ok())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.clone());
        for comp in rel.components() {
            parts.push(comp.as_os_str().to_string_lossy().into_owned());
        }
    } else {
        parts.push(d.doc.name());
    }
    let line = d.doc.char_to_line(head);
    let symbols = crate::wb::lsp_ui::symbol_path(wb, doc_id, line);
    let mut x = r.x + 16.0;
    let n = parts.len();
    for (i, part) in parts.iter().enumerate() {
        if i + 1 == n {
            let (icon, col) = file_icon(part);
            draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), icon, col);
            x += 20.0;
        }
        let w = p.measure(part, m.ui);
        line_text(p, x, r.y, r.h, r, part, m.ui, c.foreground_dim);
        x += w + 4.0;
        if i + 1 < n || !symbols.is_empty() {
            draw::icon16(
                p,
                Rect::new(x, r.y, 16.0, r.h),
                "chevron-right",
                c.foreground_faint,
            );
            x += 18.0;
        }
    }
    for (i, (kind, name)) in symbols.iter().enumerate() {
        draw::icon16(
            p,
            Rect::new(x, r.y, 16.0, r.h),
            crate::wb::lsp_ui::symbol_icon(*kind),
            crate::wb::lsp_ui::symbol_color(&c, *kind),
        );
        x += 20.0;
        let w = p.measure(name, m.ui);
        line_text(p, x, r.y, r.h, r, name, m.ui, c.foreground_dim);
        x += w + 4.0;
        if i + 1 < symbols.len() {
            draw::icon16(
                p,
                Rect::new(x, r.y, 16.0, r.h),
                "chevron-right",
                c.foreground_faint,
            );
            x += 18.0;
        }
    }
}

/// The empty editor area: logo and the most useful keys.
fn paint_watermark(wb: &mut Workbench, p: &mut Painter<'_>, r: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    draw::rect(p, r, c.editor_bg);
    let cx = r.x + r.w / 2.0;
    let top = r.y + r.h / 2.0 - 150.0;
    let logo = Rect::new(cx - 60.0, top, 120.0, 120.0);
    draw::icon(p, logo, "star", c.foreground_faint.with_alpha(0x40));
    let entries = [
        ("workbench.action.showCommands", tr("Alle Befehle anzeigen")),
        ("workbench.action.quickOpen", tr("Gehe zu Datei")),
        ("workbench.action.findInFiles", tr("In Dateien suchen")),
        (
            "workbench.action.terminal.toggleTerminal",
            tr("Terminal umschalten"),
        ),
        ("moritzedit.dualPane.toggle", tr("Zwei-Ordner-Ansicht")),
        ("workbench.action.files.openFolder", tr("Ordner öffnen")),
    ];
    let mut y = logo.bottom() + 24.0;
    for (cmd, text) in entries {
        let key = wb
            .keymap
            .key_for(cmd)
            .map(|k| k.display())
            .unwrap_or_default();
        draw::label_end(
            p,
            Rect::new(cx - 250.0, y, 240.0, 24.0),
            text,
            m.ui,
            c.foreground_dim,
        );
        label(
            p,
            Rect::new(cx + 10.0, y, 240.0, 24.0),
            &key,
            m.ui,
            c.foreground_faint,
        );
        y += 26.0;
    }
}

/// Click in the tab bar; returns true when a drag starts.
pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    gi: usize,
    pos: Point,
    button: MouseButton,
    clicks: u32,
) -> bool {
    let g_rect = wb.groups[gi].rect;
    let bar = Rect::new(g_rect.x, g_rect.y, g_rect.w, wb.m.tab_h);
    let content = content_rect(wb, gi);
    // Breadcrumbs: open the symbol picker.
    if breadcrumbs_visible(wb, gi)
        && Rect::new(content.x, content.y - 22.0, content.w, 22.0).contains(pos)
    {
        wb.run(cx, "workbench.action.gotoSymbol", None);
        return true;
    }
    if !bar.contains(pos)
        || wb.groups[gi].tabs.is_empty()
        || wb.settings.str("workbench.editor.showTabs") == "none"
    {
        return false;
    }
    for (r, _, cmd) in actions_rects(wb, gi) {
        if r.contains(pos) {
            if cmd == "tabs.more" {
                let items = vec![
                    (
                        tr("Alle schließen").to_owned(),
                        "workbench.action.closeEditorsInGroup".to_owned(),
                    ),
                    (
                        tr("Gespeicherte schließen").to_owned(),
                        "workbench.action.closeUnmodifiedEditors".to_owned(),
                    ),
                    (String::new(), String::new()),
                    (
                        tr("Editor teilen").to_owned(),
                        "workbench.action.splitEditor".to_owned(),
                    ),
                    (
                        tr("Nach unten teilen").to_owned(),
                        "workbench.action.splitEditorDown".to_owned(),
                    ),
                    (String::new(), String::new()),
                    (
                        tr("Alle Editoren nach Darstellung anzeigen").to_owned(),
                        "workbench.action.showAllEditors".to_owned(),
                    ),
                ];
                overlay::open_context(wb, Point::new(r.x - 200.0, r.bottom()), items);
            } else {
                wb.run(cx, cmd, None);
            }
            return true;
        }
    }
    let rects = tab_rects(wb, None, gi);
    for (i, r) in rects.iter().enumerate() {
        if !r.contains(pos) {
            continue;
        }
        let close = Rect::new(r.right() - 28.0, r.y + 10.0, 20.0, 20.0);
        if button == MouseButton::Middle
            || (button == MouseButton::Left && close.contains(pos) && !wb.groups[gi].tabs[i].pinned)
        {
            crate::wb::files::close_tab(wb, cx, gi, i, false);
            return true;
        }
        wb.groups[gi].active = i;
        wb.groups[gi].touch();
        wb.focus = Focus::Editor;
        if button == MouseButton::Right {
            let items = vec![
                (tr("Schließen").to_owned(), format!("tabs.close|{i}")),
                (
                    tr("Andere schließen").to_owned(),
                    "workbench.action.closeOtherEditors".to_owned(),
                ),
                (
                    tr("Rechts schließen").to_owned(),
                    "workbench.action.closeEditorsToTheRight".to_owned(),
                ),
                (
                    tr("Gespeicherte schließen").to_owned(),
                    "workbench.action.closeUnmodifiedEditors".to_owned(),
                ),
                (
                    tr("Alle schließen").to_owned(),
                    "workbench.action.closeEditorsInGroup".to_owned(),
                ),
                (String::new(), String::new()),
                (
                    tr("Pfad kopieren").to_owned(),
                    "workbench.action.files.copyPathOfActiveFile".to_owned(),
                ),
                (
                    tr("Relativen Pfad kopieren").to_owned(),
                    "workbench.action.files.copyRelativePathOfActiveFile".to_owned(),
                ),
                (String::new(), String::new()),
                (
                    tr("Im Explorer anzeigen").to_owned(),
                    "workbench.files.action.showActiveFileInExplorer".to_owned(),
                ),
                (
                    tr("Enthaltenden Ordner öffnen").to_owned(),
                    "revealFileInOS".to_owned(),
                ),
                (String::new(), String::new()),
                (
                    tr("Behalten").to_owned(),
                    "workbench.action.keepEditor".to_owned(),
                ),
                (
                    if wb.groups[gi].tabs[i].pinned {
                        tr("Lösen")
                    } else {
                        tr("Anheften")
                    }
                    .to_owned(),
                    if wb.groups[gi].tabs[i].pinned {
                        "workbench.action.unpinEditor"
                    } else {
                        "workbench.action.pinEditor"
                    }
                    .to_owned(),
                ),
                (String::new(), String::new()),
                (
                    tr("Rechts teilen").to_owned(),
                    "workbench.action.splitEditor".to_owned(),
                ),
                (
                    tr("Nach unten teilen").to_owned(),
                    "workbench.action.splitEditorDown".to_owned(),
                ),
            ];
            overlay::open_context(wb, pos, items);
            return true;
        }
        if clicks >= 2 {
            wb.groups[gi].tabs[i].preview = false;
        }
        wb.drag = WbDrag::Tab {
            group: gi,
            index: i,
            start: pos,
            moved: false,
        };
        cx.request_paint();
        wb.update_title();
        return true;
    }
    // Double click on the empty bar: new untitled file.
    if clicks >= 2 && button == MouseButton::Left {
        wb.run(cx, "workbench.action.files.newUntitledFile", None);
    }
    true
}

pub fn drag_move(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    if let WbDrag::Tab {
        group,
        index,
        start,
        moved,
    } = wb.drag
    {
        if !moved && (pos.x - start.x).abs() + (pos.y - start.y).abs() > 6.0 {
            wb.drag = WbDrag::Tab {
                group,
                index,
                start,
                moved: true,
            };
        }
        cx.request_paint();
    }
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>, drag: WbDrag, pos: Point) {
    let WbDrag::Tab {
        group,
        index,
        moved: true,
        ..
    } = drag
    else {
        return;
    };
    // Into another group, or reorder in the same bar.
    for gi in 0..wb.groups.len() {
        let gr = wb.groups[gi].rect;
        if !gr.contains(pos) {
            continue;
        }
        let rects = tab_rects(wb, None, gi);
        let mut to = rects
            .iter()
            .position(|r| pos.x < r.x + r.w / 2.0)
            .unwrap_or(rects.len());
        if gi == group {
            if to > index {
                to -= 1;
            }
            if to != index && index < wb.groups[gi].tabs.len() {
                let t = wb.groups[gi].tabs.remove(index);
                let to = to.min(wb.groups[gi].tabs.len());
                wb.groups[gi].tabs.insert(to, t);
                wb.groups[gi].active = to;
            }
        } else if index < wb.groups[group].tabs.len() {
            let t = wb.groups[group].tabs.remove(index);
            let to = to.min(wb.groups[gi].tabs.len());
            wb.groups[gi].tabs.insert(to, t);
            wb.groups[gi].active = to;
            wb.groups[gi].touch();
            let g = &mut wb.groups[group];
            g.active = g.active.min(g.tabs.len().saturating_sub(1));
            wb.active_group = gi;
            crate::wb::files::drop_empty_groups(wb);
        }
        cx.request_paint();
        return;
    }
}

pub fn tooltip(wb: &mut Workbench, pos: Point) -> Option<(String, Point)> {
    for gi in 0..wb.groups.len() {
        let g = wb.groups[gi].rect;
        if !Rect::new(g.x, g.y, g.w, wb.m.tab_h).contains(pos) {
            continue;
        }
        let rects = tab_rects(wb, None, gi);
        for (i, r) in rects.iter().enumerate() {
            if r.contains(pos) {
                let t = &wb.groups[gi].tabs[i];
                let text = match &t.content {
                    Content::Text(v) => wb
                        .docs
                        .get(&v.doc)
                        .and_then(|d| d.doc.path.as_ref().map(|p| p.display().to_string()))
                        .unwrap_or_else(|| title_of(wb, t)),
                    _ => title_of(wb, t),
                };
                return Some((text, Point::new(r.x, r.bottom() + 4.0)));
            }
        }
        for (r, _, cmd) in actions_rects(wb, gi) {
            if r.contains(pos) {
                let t = match cmd {
                    "workbench.action.splitEditor" => tr("Editor rechts teilen (Strg+\\)"),
                    "markdown.showPreviewToSide" => tr("Vorschau an der Seite öffnen"),
                    "workbench.action.terminal.runActiveFile" => tr("Datei ausführen"),
                    _ => tr("Weitere Aktionen …"),
                };
                return Some((t.to_owned(), Point::new(r.x - 80.0, r.bottom() + 4.0)));
            }
        }
    }
    None
}
