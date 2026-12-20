// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Editor tabs that are not text: welcome page, settings editor, keyboard
//! shortcuts, Markdown preview, diffs and images.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, Keysym, Modifiers, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::text::FontSpec;
use orbit_kit::theme::Rgba;
use orbit_kit::tiny_skia::Pixmap;
use orbit_kit::widget::PaintCx;
use orbit_kit::Cx;
use serde_json::Value;

use crate::colors::Colors;
use crate::commands::{self, Chord, Stroke, COMMANDS};
use crate::settings::{self, Kind, DEFS};
use crate::wb::draw::{self, label, line_text, Metrics};
use crate::wb::field::{LineInput, Outcome};
use crate::wb::quick::{self, Item};
use crate::wb::{Content, Focus, Tab, Workbench};

#[derive(Default)]
pub struct WelcomeState {
    pub scroll: f32,
    pub hits: Vec<(Rect, String)>,
}

#[derive(Default)]
pub struct SettingsState {
    pub search: LineInput,
    pub scroll: f32,
    pub hits: Vec<(Rect, String)>,
    pub workspace: bool,
}

#[derive(Default)]
pub struct KeysState {
    pub search: LineInput,
    pub scroll: f32,
    pub selected: usize,
    /// Recording keys for this command.
    pub recording: Option<String>,
    pub recorded: Vec<Stroke>,
}

pub struct MarkdownState {
    pub doc: u64,
    pub scroll: f32,
}

pub struct DiffState {
    pub title: String,
    pub left: Vec<String>,
    pub right: Vec<String>,
    /// (left line, right line, kind) per row; kind 0 same, 1 removed, 2 added, 3 changed.
    pub rows: Vec<(Option<usize>, Option<usize>, u8)>,
    pub scroll: f32,
    pub path: Option<PathBuf>,
    pub side_by_side: bool,
}

pub struct ImageState {
    pub path: PathBuf,
    pub image: Option<Arc<Pixmap>>,
    pub size: (u32, u32),
    pub zoom: f32,
    pub error: Option<String>,
}

fn add(wb: &mut Workbench, content: Content) {
    let id = wb.next_tab;
    wb.next_tab += 1;
    let g = wb.group_mut();
    let at = (g.active + 1).min(g.tabs.len());
    g.tabs.insert(
        at,
        Tab {
            id,
            content,
            preview: false,
            pinned: false,
        },
    );
    g.active = at;
    g.touch();
    wb.focus = Focus::Editor;
}

fn focus_existing(wb: &mut Workbench, f: impl Fn(&Content) -> bool) -> bool {
    for gi in 0..wb.groups.len() {
        if let Some(i) = wb.groups[gi].tabs.iter().position(|t| f(&t.content)) {
            wb.active_group = gi;
            wb.groups[gi].active = i;
            wb.focus = Focus::Editor;
            return true;
        }
    }
    false
}

pub fn open_welcome(wb: &mut Workbench, _cx: &mut Cx<'_>) {
    if !focus_existing(wb, |c| matches!(c, Content::Welcome(_))) {
        add(wb, Content::Welcome(WelcomeState::default()));
    }
}

pub fn open_settings(wb: &mut Workbench, _cx: &mut Cx<'_>, query: Option<String>) {
    if !focus_existing(wb, |c| matches!(c, Content::Settings(_))) {
        add(wb, Content::Settings(SettingsState::default()));
    }
    if let (Some(q), Some(Content::Settings(s))) = (
        query,
        wb.group_mut().active_tab_mut().map(|t| &mut t.content),
    ) {
        s.search.set(&q);
    }
}

pub fn open_keybindings(wb: &mut Workbench, _cx: &mut Cx<'_>) {
    if !focus_existing(wb, |c| matches!(c, Content::Keybindings(_))) {
        add(wb, Content::Keybindings(KeysState::default()));
    }
}

pub fn open_markdown(wb: &mut Workbench, cx: &mut Cx<'_>, aside: bool) {
    let Some(doc) = wb.active_doc_id() else {
        return;
    };
    if focus_existing(wb, |c| matches!(c, Content::Markdown(m) if m.doc == doc)) {
        return;
    }
    if aside {
        let at = wb.active_group + 1;
        if at >= wb.groups.len() {
            wb.groups.push(crate::wb::Group::default());
            wb.group_sizes = vec![1.0 / wb.groups.len() as f32; wb.groups.len()];
        }
        wb.active_group = at;
    }
    add(wb, Content::Markdown(MarkdownState { doc, scroll: 0.0 }));
    if aside {
        wb.active_group -= 1;
    }
    cx.request_paint();
}

pub fn open_playground(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let text = tr("# Editor-Spielwiese\n\nProbiere hier die Funktionen des Editors aus:\n\n- Alt+Klick setzt weitere Cursor, Strg+D wählt das nächste Vorkommen.\n- Alt+↑/↓ verschiebt Zeilen, Umschalt+Alt+↓ kopiert sie.\n- Strg+/ kommentiert, Strg+Umschalt+[ faltet.\n- Strg+Umschalt+P öffnet die Befehlspalette.\n\n```python\ndef hallo(name):\n    return f'Hallo {name}'\n\nfor n in ['Moritz', 'Welt']:\n    print(hallo(n))\n```\n");
    crate::wb::files::new_untitled(wb, cx, Some(("markdown", text.to_owned())));
}

pub fn open_image(wb: &mut Workbench, _cx: &mut Cx<'_>, path: &Path) {
    let p = path.to_path_buf();
    if focus_existing(wb, |c| matches!(c, Content::Image(i) if i.path == p)) {
        return;
    }
    let (image, size, error) = match image::open(path) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let mut data = rgba.into_raw();
            // Premultiply for tiny-skia.
            for px in data.chunks_mut(4) {
                let a = u16::from(px[3]);
                px[0] = ((u16::from(px[0]) * a) / 255) as u8;
                px[1] = ((u16::from(px[1]) * a) / 255) as u8;
                px[2] = ((u16::from(px[2]) * a) / 255) as u8;
            }
            let pm = orbit_kit::tiny_skia::IntSize::from_wh(w, h)
                .and_then(|s| Pixmap::from_vec(data, s));
            (pm.map(Arc::new), (w, h), None)
        }
        Err(e) => (None, (0, 0), Some(e.to_string())),
    };
    add(
        wb,
        Content::Image(ImageState {
            path: p,
            image,
            size,
            zoom: 0.0,
            error,
        }),
    );
}

pub fn open_diff(
    wb: &mut Workbench,
    _cx: &mut Cx<'_>,
    title: &str,
    left: String,
    right: String,
    path: Option<PathBuf>,
) {
    use similar::{ChangeTag, TextDiff};
    let ignore_ws = wb.settings.bool("diffEditor.ignoreTrimWhitespace");
    let l: Vec<String> = left.lines().map(str::to_owned).collect();
    let r: Vec<String> = right.lines().map(str::to_owned).collect();
    let norm = |v: &[String]| -> String {
        v.iter()
            .map(|s| {
                if ignore_ws {
                    s.trim().to_owned()
                } else {
                    s.clone()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (ln, rn) = (norm(&l), norm(&r));
    let diff = TextDiff::configure()
        .timeout(std::time::Duration::from_secs(2))
        .diff_lines(&ln, &rn);
    let mut rows = Vec::new();
    for op in diff.ops() {
        let mut removed = Vec::new();
        let mut added = Vec::new();
        for ch in diff.iter_changes(op) {
            match ch.tag() {
                ChangeTag::Equal => {
                    rows.push((ch.old_index(), ch.new_index(), 0u8));
                }
                ChangeTag::Delete => removed.push(ch.old_index()),
                ChangeTag::Insert => added.push(ch.new_index()),
            }
        }
        let n = removed.len().max(added.len());
        for i in 0..n {
            let a = removed.get(i).copied().flatten();
            let b = added.get(i).copied().flatten();
            let kind = match (a, b) {
                (Some(_), Some(_)) => 3,
                (Some(_), None) => 1,
                _ => 2,
            };
            rows.push((a, b, kind));
        }
    }
    let side = wb.settings.bool("diffEditor.renderSideBySide");
    add(
        wb,
        Content::Diff(DiffState {
            title: title.to_owned(),
            left: l,
            right: r,
            rows,
            scroll: 0.0,
            path,
            side_by_side: side,
        }),
    );
}

pub fn open_diff_files(wb: &mut Workbench, cx: &mut Cx<'_>, a: &Path, b: &Path) {
    let l = std::fs::read_to_string(a).unwrap_or_default();
    let r = std::fs::read_to_string(b).unwrap_or_default();
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    open_diff(
        wb,
        cx,
        &format!("{} ↔ {}", name(a), name(b)),
        l,
        r,
        Some(b.to_path_buf()),
    );
}

pub fn compare_with_saved(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    let Some(d) = wb.docs.get(&id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let saved = std::fs::read(&p)
        .map(|b| crate::text::buffer::decode(&b).0)
        .unwrap_or_default();
    let cur = d.doc.text();
    let name = d.doc.name();
    open_diff(
        wb,
        cx,
        &tr!("{n} (gespeichert) ↔ (aktuell)", n = name),
        saved,
        cur,
        Some(p),
    );
}

pub fn copy_text(wb: &mut Workbench) -> Option<String> {
    match &wb.group().active_tab()?.content {
        Content::Diff(d) => Some(d.right.join("\n")),
        Content::Markdown(m) => wb.docs.get(&m.doc).map(|d| d.doc.text()),
        _ => None,
    }
}

// --- painting ----------------------------------------------------------------

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>, _pcx: &PaintCx, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    draw::rect(p, rect, c.editor_bg);
    let kind = match wb.groups[gi].active_tab().map(|t| &t.content) {
        Some(Content::Welcome(_)) => 0,
        Some(Content::Settings(_)) => 1,
        Some(Content::Keybindings(_)) => 2,
        Some(Content::Markdown(_)) => 3,
        Some(Content::Diff(_)) => 4,
        Some(Content::Image(_)) => 5,
        Some(Content::Dual(_)) => 6,
        _ => 9,
    };
    p.push_clip(rect);
    match kind {
        0 => paint_welcome(wb, p, gi, rect),
        1 => paint_settings(wb, p, gi, rect),
        2 => paint_keys(wb, p, gi, rect),
        3 => paint_markdown(wb, p, gi, rect),
        4 => paint_diff(wb, p, gi, rect),
        5 => paint_image(wb, p, gi, rect, &c, &m),
        6 => crate::wb::dual::paint(wb, p, gi, rect),
        _ => {}
    }
    p.pop_clip();
}

fn paint_welcome(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let scroll = match wb.groups[gi].active_tab().map(|t| &t.content) {
        Some(Content::Welcome(w)) => w.scroll,
        _ => 0.0,
    };
    let mut hits: Vec<(Rect, String)> = Vec::new();
    let left = rect.x + (rect.w * 0.1).max(30.0);
    let mut y = rect.y + 50.0 - scroll;
    draw::icon(p, Rect::new(left, y, 56.0, 56.0), "star", c.accent);
    label(
        p,
        Rect::new(left + 72.0, y + 2.0, 600.0, 36.0),
        "MoritzEdit Neo",
        m.heading,
        c.foreground,
    );
    label(
        p,
        Rect::new(left + 74.0, y + 38.0, 600.0, 22.0),
        tr("Bearbeitung neu entwickelt – für PinkStarOS und jedes Linux"),
        m.ui,
        c.foreground_dim,
    );
    y += 100.0;
    let col_w = ((rect.w - (left - rect.x) * 2.0) / 2.0 - 20.0).max(260.0);
    let right = left + col_w + 40.0;
    let mut ly = y;
    label(
        p,
        Rect::new(left, ly, col_w, 26.0),
        tr("Start"),
        m.title,
        c.foreground,
    );
    ly += 34.0;
    let start = [
        (
            "new-file",
            tr("Neue Datei …"),
            "workbench.action.files.newUntitledFile",
        ),
        (
            "go-to-file",
            tr("Datei öffnen …"),
            "workbench.action.files.openFile",
        ),
        (
            "folder-open",
            tr("Ordner öffnen …"),
            "workbench.action.files.openFolder",
        ),
        ("branch", tr("Git-Repository klonen …"), "git.clone"),
        (
            "dual",
            tr("Zwei-Ordner-Ansicht"),
            "moritzedit.dualPane.toggle",
        ),
        (
            "terminal",
            tr("Terminal öffnen"),
            "workbench.action.terminal.toggleTerminal",
        ),
    ];
    for (icon, text, cmd) in start {
        let r = Rect::new(left, ly, col_w, 26.0);
        let hov = r.contains(wb.pointer);
        draw::icon16(p, Rect::new(r.x, r.y, 16.0, r.h), icon, c.link);
        line_text(
            p,
            r.x + 26.0,
            r.y,
            r.h,
            r,
            text,
            m.ui,
            if hov { c.accent } else { c.link },
        );
        hits.push((r, cmd.to_owned()));
        ly += 28.0;
    }
    ly += 20.0;
    label(
        p,
        Rect::new(left, ly, col_w, 26.0),
        tr("Zuletzt verwendet"),
        m.title,
        c.foreground,
    );
    ly += 34.0;
    let recent: Vec<PathBuf> = wb.state.recent_folders.iter().take(6).cloned().collect();
    if recent.is_empty() {
        label(
            p,
            Rect::new(left, ly, col_w, 22.0),
            tr("Noch keine zuletzt geöffneten Ordner."),
            m.ui,
            c.foreground_dim,
        );
    }
    for f in recent {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let r = Rect::new(left, ly, col_w, 24.0);
        let w = p.measure(&name, m.ui);
        line_text(
            p,
            r.x,
            r.y,
            r.h,
            r,
            &name,
            m.ui,
            if r.contains(wb.pointer) {
                c.accent
            } else {
                c.link
            },
        );
        line_text(
            p,
            r.x + w + 12.0,
            r.y,
            r.h,
            r,
            &f.parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            m.ui_small,
            c.foreground_dim,
        );
        hits.push((r, format!("recent.open|{}", f.display())));
        ly += 26.0;
    }
    // Walkthroughs on the right.
    let mut ry = y;
    label(
        p,
        Rect::new(right, ry, col_w, 26.0),
        tr("Erste Schritte"),
        m.title,
        c.foreground,
    );
    ry += 34.0;
    let cards = [
        (
            "star",
            tr("Farbdesign wählen"),
            tr("PinkStar Dark, Light oder hoher Kontrast."),
            "workbench.action.selectTheme",
        ),
        (
            "info",
            tr("Sprache: Deutsch / English"),
            tr("Die Oberfläche wechselt sofort, auch mit Alt+L."),
            "moritzedit.changeLanguage",
        ),
        (
            "keyboard",
            tr("Tastenbelegung: VS Code oder mzed"),
            tr("Strg+O, Strg+X, Strg+K und Strg+W wie in VS Code oder wie in mzed."),
            "moritzedit.chooseKeymap",
        ),
        (
            "gear",
            tr("Einstellungen anpassen"),
            tr("Alle Einstellungen grafisch oder als settings.json."),
            "workbench.action.openSettings",
        ),
        (
            "symbol-keyword",
            tr("Tastenkombinationen"),
            tr("Wie in VS Code; alle lassen sich ändern."),
            "workbench.action.openGlobalKeybindings",
        ),
        (
            "debug",
            tr("Ausführen und Debuggen"),
            tr("F5 startet, Strg+F5 führt die aktive Datei aus."),
            "workbench.view.debug",
        ),
        (
            "check",
            tr("Sprachserver"),
            tr("Installierte Server (pylsp, rust-analyzer, clangd …) starten automatisch."),
            "lsp.status",
        ),
    ];
    for (icon, title, text, cmd) in cards {
        let r = Rect::new(right, ry, col_w, 58.0);
        let hov = r.contains(wb.pointer);
        draw::round(p, r, 6.0, if hov { c.list_hover } else { c.widget_bg });
        if hov {
            draw::outline(p, r, 6.0, c.accent.with_alpha(0x80));
        }
        draw::icon(
            p,
            Rect::new(r.x + 14.0, r.y + 17.0, 24.0, 24.0),
            icon,
            c.accent,
        );
        label(
            p,
            Rect::new(r.x + 52.0, r.y + 8.0, r.w - 64.0, 22.0),
            title,
            m.ui_bold,
            c.foreground,
        );
        label(
            p,
            Rect::new(r.x + 52.0, r.y + 30.0, r.w - 64.0, 20.0),
            text,
            m.ui_small,
            c.foreground_dim,
        );
        hits.push((r, cmd.to_owned()));
        ry += 66.0;
    }
    let show = wb.settings.str("workbench.startupEditor") == "welcomePage";
    let cb = Rect::new(rect.x + rect.w / 2.0 - 140.0, ly.max(ry) + 30.0, 18.0, 18.0);
    draw::round(p, cb, 3.0, c.input_bg);
    draw::outline(p, cb, 3.0, c.input_border);
    if show {
        draw::icon16(p, cb, "check", c.accent);
    }
    label(
        p,
        Rect::new(cb.right() + 8.0, cb.y - 2.0, 300.0, 22.0),
        tr("Willkommensseite beim Start anzeigen"),
        m.ui,
        c.foreground,
    );
    hits.push((
        Rect::new(cb.x, cb.y, 320.0, 20.0),
        format!(
            "settings.set|workbench.startupEditor=\"{}\"",
            if show { "none" } else { "welcomePage" }
        ),
    ));
    if let Some(Content::Welcome(w)) = wb.groups[gi].active_tab_mut().map(|t| &mut t.content) {
        w.hits = hits;
    }
}

fn humanize(key: &str) -> (String, String) {
    let mut parts: Vec<&str> = key.split('.').collect();
    let last = parts.pop().unwrap_or("");
    let mut title = String::new();
    for (i, ch) in last.chars().enumerate() {
        if i == 0 {
            title.extend(ch.to_uppercase());
        } else if ch.is_uppercase() {
            title.push(' ');
            title.push(ch);
        } else {
            title.push(ch);
        }
    }
    let cat: Vec<String> = parts
        .iter()
        .map(|p| {
            let mut s = String::new();
            for (i, ch) in p.chars().enumerate() {
                if i == 0 {
                    s.extend(ch.to_uppercase());
                } else {
                    s.push(ch);
                }
            }
            s
        })
        .collect();
    (cat.join(" › "), title)
}

fn shown_settings(wb: &Workbench, q: &str) -> Vec<&'static settings::Def> {
    let q = q.to_lowercase();
    if let Some(rest) = q.strip_prefix("@modified") {
        let rest = rest.trim();
        return DEFS
            .iter()
            .filter(|d| wb.settings.is_modified(d.key) && d.key.to_lowercase().contains(rest))
            .collect();
    }
    DEFS.iter()
        .filter(|d| {
            q.is_empty()
                || d.key.to_lowercase().contains(&q)
                || orbit_i18n::tr_text(d.desc).to_lowercase().contains(&q)
                || humanize(d.key).1.to_lowercase().contains(&q)
        })
        .collect()
}

fn paint_settings(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let (query, caret, scroll) = match wb.groups[gi].active_tab().map(|t| &t.content) {
        Some(Content::Settings(s)) => (s.search.text.clone(), s.search.caret, s.scroll),
        _ => return,
    };
    let mut hits = Vec::new();
    let pad = (rect.w * 0.08).max(20.0);
    let inner = Rect::new(rect.x + pad, rect.y, rect.w - 2.0 * pad, rect.h);
    let sr = Rect::new(inner.x, rect.y + 14.0, inner.w, 30.0);
    draw::input(
        p,
        sr,
        &query,
        tr("Einstellungen durchsuchen"),
        Some(caret),
        None,
        wb.focus == Focus::Editor,
        &c,
        m.ui,
    );
    let json_btn = Rect::new(inner.right() - 26.0, rect.y + 52.0, 24.0, 24.0);
    draw::tool(
        p,
        json_btn,
        "go-to-file",
        json_btn.contains(wb.pointer),
        false,
        &c,
    );
    hits.push((json_btn, "workbench.action.openSettingsJson".to_owned()));
    label(
        p,
        Rect::new(inner.x, rect.y + 52.0, 300.0, 24.0),
        tr("Benutzer"),
        m.ui_bold,
        c.accent,
    );
    draw::rect(p, Rect::new(inner.x, rect.y + 76.0, 70.0, 2.0), c.accent);
    let list_top = rect.y + 88.0;
    let list = Rect::new(rect.x, list_top, rect.w, rect.bottom() - list_top);
    p.push_clip(list);
    let defs = shown_settings(wb, &query);
    let mut y = list_top + 8.0 - scroll;
    let mut last_cat = "";
    for d in defs {
        let cat = settings::category(d.key);
        if cat != last_cat {
            label(
                p,
                Rect::new(inner.x, y, inner.w, 30.0),
                orbit_i18n::tr_text(cat),
                m.title,
                c.foreground,
            );
            y += 38.0;
            last_cat = cat;
        }
        let row_h = 74.0;
        if y + row_h > list.y && y < list.bottom() {
            let r = Rect::new(inner.x - 12.0, y - 4.0, inner.w + 24.0, row_h);
            if r.contains(wb.pointer) {
                draw::round(p, r, 4.0, c.list_hover.with_alpha(0x80));
            }
            let modified = wb.settings.is_modified(d.key);
            if modified {
                draw::rect(p, Rect::new(inner.x - 10.0, y, 2.0, row_h - 12.0), c.accent);
            }
            let (cat_s, title) = humanize(d.key);
            let cw = p.measure(&format!("{cat_s}: "), m.ui_bold);
            line_text(
                p,
                inner.x,
                y,
                20.0,
                inner,
                &format!("{cat_s}: "),
                m.ui_bold,
                c.foreground_dim,
            );
            line_text(
                p,
                inner.x + cw,
                y,
                20.0,
                inner,
                &title,
                m.ui_bold,
                c.foreground,
            );
            label(
                p,
                Rect::new(inner.x, y + 20.0, inner.w, 20.0),
                orbit_i18n::tr_text(d.desc),
                m.ui_small,
                c.foreground_dim,
            );
            let cy = y + 42.0;
            let v = wb.settings.get(d.key);
            match d.kind {
                Kind::Bool => {
                    let on = v.as_bool().unwrap_or(false);
                    let cb = Rect::new(inner.x, cy + 2.0, 18.0, 18.0);
                    draw::round(p, cb, 3.0, if on { c.accent } else { c.input_bg });
                    draw::outline(p, cb, 3.0, c.input_border);
                    if on {
                        draw::icon16(p, cb, "check", c.button_fg);
                    }
                    label(
                        p,
                        Rect::new(cb.right() + 8.0, cy, 400.0, 22.0),
                        if on { tr("Ein") } else { tr("Aus") },
                        m.ui,
                        c.foreground,
                    );
                    hits.push((
                        Rect::new(cb.x, cb.y, 200.0, 20.0),
                        format!("settings.set|{}={}", d.key, !on),
                    ));
                }
                Kind::Choice(opts) => {
                    let cur = v
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string());
                    let br = Rect::new(inner.x, cy, 260.0, 24.0);
                    draw::round(p, br, 2.0, c.input_bg);
                    draw::outline(p, br, 2.0, c.input_border);
                    label(
                        p,
                        Rect::new(br.x + 8.0, br.y, br.w - 30.0, br.h),
                        &cur.replace('\n', "\\n").replace('\r', "\\r"),
                        m.ui,
                        c.foreground,
                    );
                    draw::icon16(
                        p,
                        Rect::new(br.right() - 22.0, br.y, 16.0, br.h),
                        "chevron-down",
                        c.foreground_dim,
                    );
                    let _ = opts;
                    hits.push((br, format!("page.choice|{}", d.key)));
                }
                Kind::Number | Kind::Text => {
                    let cur = match &v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let br = Rect::new(inner.x, cy, 360.0f32.min(inner.w), 24.0);
                    draw::input(p, br, &cur, "", None, None, false, &c, m.ui);
                    hits.push((br, format!("page.edit|{}", d.key)));
                }
                Kind::Json => {
                    let r2 = Rect::new(inner.x, cy, 260.0, 22.0);
                    line_text(
                        p,
                        r2.x,
                        r2.y,
                        r2.h,
                        r2,
                        tr("In settings.json bearbeiten"),
                        m.ui,
                        c.link,
                    );
                    hits.push((r2, "workbench.action.openSettingsJson".to_owned()));
                }
            }
            if modified {
                let rr = Rect::new(inner.right() - 24.0, y, 22.0, 22.0);
                draw::tool(p, rr, "discard", rr.contains(wb.pointer), false, &c);
                hits.push((rr, format!("settings.reset|{}", d.key)));
            }
        }
        y += row_h;
    }
    p.pop_clip();
    if let Some(Content::Settings(s)) = wb.groups[gi].active_tab_mut().map(|t| &mut t.content) {
        s.hits = hits
            .into_iter()
            .filter(|(r, _)| r.y + r.h > list_top || r.y < list_top - 30.0)
            .collect();
        let total = y + scroll - list_top;
        s.scroll = s.scroll.min((total - list.h + 40.0).max(0.0));
    }
}

fn shown_commands(wb: &Workbench, q: &str) -> Vec<(&'static commands::Command, Vec<String>)> {
    let q = q.to_lowercase();
    COMMANDS
        .iter()
        .map(|c| {
            (
                c,
                wb.keymap
                    .keys_for(c.id)
                    .into_iter()
                    .map(Chord::display)
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(c, keys)| {
            q.is_empty()
                || commands::label(c).to_lowercase().contains(&q)
                || c.id.contains(&q)
                || keys.iter().any(|k| k.to_lowercase().contains(&q))
        })
        .collect()
}

fn paint_keys(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let Some(Content::Keybindings(k)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let (query, caret, scroll, sel, rec, recorded) = (
        k.search.text.clone(),
        k.search.caret,
        k.scroll,
        k.selected,
        k.recording.clone(),
        k.recorded.clone(),
    );
    let sr = Rect::new(rect.x + 20.0, rect.y + 12.0, rect.w - 70.0, 30.0);
    draw::input(
        p,
        sr,
        &query,
        tr("In Tastenkombinationen suchen"),
        Some(caret),
        None,
        wb.focus == Focus::Editor && rec.is_none(),
        &c,
        m.ui,
    );
    let jb = Rect::new(rect.right() - 40.0, rect.y + 15.0, 24.0, 24.0);
    draw::tool(p, jb, "go-to-file", jb.contains(wb.pointer), false, &c);
    let head = Rect::new(rect.x, rect.y + 52.0, rect.w, 24.0);
    draw::rect(p, head, c.section_header_bg);
    let col = [
        rect.x + 20.0,
        rect.x + rect.w * 0.45,
        rect.x + rect.w * 0.68,
        rect.x + rect.w * 0.86,
    ];
    label(
        p,
        Rect::new(col[0], head.y, 200.0, head.h),
        tr("Befehl"),
        m.ui_bold,
        c.foreground,
    );
    label(
        p,
        Rect::new(col[1], head.y, 200.0, head.h),
        tr("Tastenzuordnung"),
        m.ui_bold,
        c.foreground,
    );
    label(
        p,
        Rect::new(col[2], head.y, 200.0, head.h),
        tr("Wenn"),
        m.ui_bold,
        c.foreground,
    );
    label(
        p,
        Rect::new(col[3], head.y, 200.0, head.h),
        tr("Quelle"),
        m.ui_bold,
        c.foreground,
    );
    let list = Rect::new(rect.x, head.bottom(), rect.w, rect.bottom() - head.bottom());
    p.push_clip(list);
    let rh = 26.0;
    let cmds = shown_commands(wb, &query);
    for (i, (cmd, keys)) in cmds.iter().enumerate() {
        let y = list.y + i as f32 * rh - scroll;
        if y + rh < list.y || y > list.bottom() {
            continue;
        }
        let r = Rect::new(rect.x, y, rect.w, rh);
        if i == sel {
            draw::rect(p, r, c.list_active);
        } else if i % 2 == 1 {
            draw::rect(p, r, c.list_hover.with_alpha(0x50));
        }
        label(
            p,
            Rect::new(col[0], y, col[1] - col[0] - 10.0, rh),
            &commands::label(cmd),
            m.ui,
            c.foreground,
        );
        let mut x = col[1];
        for kstr in keys.iter().take(2) {
            let w = p.measure(kstr, m.ui_small) + 12.0;
            let kr = Rect::new(x, y + 4.0, w, rh - 8.0);
            draw::round(p, kr, 3.0, c.button_secondary.with_alpha(0xA0));
            draw::label_center(p, kr, kstr, m.ui_small, c.foreground);
            x += w + 6.0;
        }
        label(
            p,
            Rect::new(col[2], y, col[3] - col[2], rh),
            commands::when_of_scope(cmd.scope),
            m.code_small,
            c.foreground_dim,
        );
        let user = wb
            .keymap
            .bindings
            .iter()
            .position(|b| b.command == cmd.id)
            .is_some_and(|i| {
                i < wb.keymap.bindings.len() - COMMANDS.iter().map(|c| c.keys.len()).sum::<usize>()
            });
        label(
            p,
            Rect::new(col[3], y, 120.0, rh),
            if user { tr("Benutzer") } else { tr("Standard") },
            m.ui_small,
            c.foreground_dim,
        );
    }
    p.pop_clip();
    if let Some(id) = rec {
        let w = 420.0f32.min(rect.w - 40.0);
        let r = Rect::new(rect.x + (rect.w - w) / 2.0, rect.y + rect.h / 3.0, w, 110.0);
        draw::floating(p, r, &c);
        let title = commands::find(&id).map(commands::label).unwrap_or(id);
        label(
            p,
            Rect::new(r.x + 16.0, r.y + 10.0, r.w - 32.0, 22.0),
            &title,
            m.ui_bold,
            c.foreground,
        );
        let shown = if recorded.is_empty() {
            tr("Gewünschte Tastenkombination drücken, dann Eingabe").to_owned()
        } else {
            Chord(recorded).display()
        };
        let ir = Rect::new(r.x + 16.0, r.y + 40.0, r.w - 32.0, 30.0);
        draw::round(p, ir, 3.0, c.input_bg);
        draw::outline(p, ir, 3.0, c.focus_border);
        draw::label_center(p, ir, &shown, m.ui, c.foreground);
        label(
            p,
            Rect::new(r.x + 16.0, r.y + 78.0, r.w - 32.0, 22.0),
            tr("Esc bricht ab, Rücktaste löscht die Zuordnung."),
            m.ui_small,
            c.foreground_dim,
        );
    }
}

// --- markdown --------------------------------------------------------------

/// A laid out line of Markdown: kind and styled runs.
#[derive(Debug, Clone)]
pub struct MdLine {
    /// 0 text, 1..6 heading, 10 code, 11 quote, 12 rule, 13 list item.
    pub kind: u8,
    pub indent: usize,
    pub runs: Vec<(String, u8, Option<Rgba>)>,
}

/// Turn Markdown into lines; style bits: 1 bold, 2 italic, 4 code, 8 link.
pub fn markdown_lines(
    text: &str,
    lang_hint: &str,
    theme: &syntect::highlighting::Theme,
) -> Vec<MdLine> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut out: Vec<MdLine> = Vec::new();
    let mut cur = MdLine {
        kind: 0,
        indent: 0,
        runs: Vec::new(),
    };
    let mut style = 0u8;
    let mut in_code: Option<String> = None;
    let mut code_buf = String::new();
    let mut list_depth = 0usize;
    let push = |out: &mut Vec<MdLine>, cur: &mut MdLine| {
        if !cur.runs.is_empty() || cur.kind == 12 {
            out.push(std::mem::replace(
                cur,
                MdLine {
                    kind: 0,
                    indent: 0,
                    runs: Vec::new(),
                },
            ));
        }
    };
    for ev in Parser::new_ext(
        text,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                push(&mut out, &mut cur);
                cur.kind = level as u8;
            }
            Event::End(TagEnd::Heading(_)) | Event::End(TagEnd::Paragraph) => {
                push(&mut out, &mut cur);
                out.push(MdLine {
                    kind: 0,
                    indent: 0,
                    runs: Vec::new(),
                });
            }
            Event::Start(Tag::Paragraph) => {}
            Event::Start(Tag::BlockQuote(_)) => cur.kind = 11,
            Event::Start(Tag::List(_)) => list_depth += 1,
            Event::End(TagEnd::List(_)) => list_depth = list_depth.saturating_sub(1),
            Event::Start(Tag::Item) => {
                push(&mut out, &mut cur);
                cur.kind = 13;
                cur.indent = list_depth;
            }
            Event::End(TagEnd::Item) => push(&mut out, &mut cur),
            Event::Start(Tag::Strong) => style |= 1,
            Event::End(TagEnd::Strong) => style &= !1,
            Event::Start(Tag::Emphasis) => style |= 2,
            Event::End(TagEnd::Emphasis) => style &= !2,
            Event::Start(Tag::Link { .. }) => style |= 8,
            Event::End(TagEnd::Link) => style &= !8,
            Event::Start(Tag::CodeBlock(kind)) => {
                push(&mut out, &mut cur);
                in_code = Some(match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(l) => {
                        let l = l.to_string();
                        if l.is_empty() {
                            lang_hint.to_owned()
                        } else {
                            l
                        }
                    }
                    _ => lang_hint.to_owned(),
                });
                code_buf.clear();
            }
            Event::End(TagEnd::CodeBlock) => {
                let lang = in_code.take().unwrap_or_default();
                let colored =
                    crate::syntax::highlight_snippet(code_buf.trim_end_matches('\n'), &lang, theme);
                for (i, line) in code_buf.trim_end_matches('\n').lines().enumerate() {
                    let spans = colored.get(i).cloned().unwrap_or_default();
                    let chars: Vec<char> = line.chars().collect();
                    let mut runs = Vec::new();
                    if spans.is_empty() {
                        runs.push((line.to_owned(), 4u8, None));
                    } else {
                        for s in spans {
                            let t: String = chars[s.start.min(chars.len())..s.end.min(chars.len())]
                                .iter()
                                .collect();
                            runs.push((t, 4, Some(s.color)));
                        }
                    }
                    out.push(MdLine {
                        kind: 10,
                        indent: 0,
                        runs,
                    });
                }
                out.push(MdLine {
                    kind: 0,
                    indent: 0,
                    runs: Vec::new(),
                });
            }
            Event::Text(t) => {
                if in_code.is_some() {
                    code_buf.push_str(&t);
                } else {
                    cur.runs.push((t.to_string(), style, None));
                }
            }
            Event::Code(t) => cur.runs.push((t.to_string(), style | 4, None)),
            Event::SoftBreak => cur.runs.push((" ".into(), style, None)),
            Event::HardBreak => push(&mut out, &mut cur),
            Event::Rule => {
                push(&mut out, &mut cur);
                out.push(MdLine {
                    kind: 12,
                    indent: 0,
                    runs: Vec::new(),
                });
            }
            Event::TaskListMarker(done) => {
                cur.runs
                    .push((if done { "☑ ".into() } else { "☐ ".into() }, style, None))
            }
            Event::Start(Tag::TableRow) | Event::Start(Tag::TableHead) => push(&mut out, &mut cur),
            Event::End(TagEnd::TableCell) => cur.runs.push(("  │  ".into(), 0, None)),
            Event::End(TagEnd::TableRow) | Event::End(TagEnd::TableHead) => {
                push(&mut out, &mut cur)
            }
            _ => {}
        }
    }
    push(&mut out, &mut cur);
    while out.last().is_some_and(|l| l.runs.is_empty() && l.kind == 0) {
        out.pop();
    }
    out
}

fn md_font(m: &Metrics, kind: u8, st: u8, serif: bool, base: f32) -> FontSpec {
    if st & 4 != 0 || kind == 10 {
        return FontSpec::code((base - 2.0).max(10.0), 400);
    }
    if (1..=6).contains(&kind) {
        let size = match kind {
            1 => base * 2.0,
            2 => base * 1.5,
            3 => base * 1.25,
            _ => base * 1.1,
        };
        return FontSpec::display(size, kind <= 2);
    }
    let _ = m;
    if serif {
        if st & 2 != 0 {
            FontSpec::serif_italic(base)
        } else if st & 1 != 0 {
            FontSpec::serif(base, 700)
        } else {
            FontSpec::serif(base, 400)
        }
    } else if st & 1 != 0 {
        FontSpec::ui_semibold(base - 3.0)
    } else if st & 2 != 0 {
        FontSpec::ui_italic(base - 3.0)
    } else {
        FontSpec::ui(base - 3.0)
    }
}

/// Draw one Markdown line in a hover (small) or the preview.
pub fn paint_md_line(
    p: &mut Painter<'_>,
    c: &Colors,
    m: &Metrics,
    r: Rect,
    l: &MdLine,
    small: bool,
) {
    let base = if small { 16.0 } else { 16.0 };
    let mut x = r.x + l.indent as f32 * 16.0;
    match l.kind {
        12 => {
            draw::hline(p, r.x, r.y + r.h / 2.0, r.w, c.border);
            return;
        }
        10 => draw::rect(
            p,
            Rect::new(r.x - 4.0, r.y, r.w + 8.0, r.h),
            c.widget_bg.mix(c.editor_bg, 0.3),
        ),
        11 => {
            draw::rect(p, Rect::new(r.x, r.y, 3.0, r.h), c.accent.with_alpha(0x80));
            x += 12.0;
        }
        13 => {
            draw::round(
                p,
                Rect::new(x + 2.0, r.y + r.h / 2.0 - 2.5, 5.0, 5.0),
                2.5,
                c.foreground_dim,
            );
            x += 16.0;
        }
        _ => {}
    }
    for (text, st, color) in &l.runs {
        let f = md_font(m, l.kind, *st, !small, base);
        let col = color.unwrap_or(if st & 8 != 0 {
            c.link
        } else if (1..=6).contains(&l.kind) {
            c.foreground
        } else {
            c.foreground.mix(c.foreground_dim, 0.15)
        });
        let w = p.measure(text, f);
        if st & 4 != 0 && l.kind != 10 {
            draw::round(
                p,
                Rect::new(x - 2.0, r.y + 2.0, w + 4.0, r.h - 4.0),
                3.0,
                c.widget_bg,
            );
        }
        let top = r.y + ((r.h - f.line_height()) / 2.0).floor();
        p.text_at(x, top, r, text, f, col);
        if st & 8 != 0 {
            draw::hline(p, x, r.bottom() - 3.0, w, col);
        }
        x += w;
        if x > r.right() {
            break;
        }
    }
}

/// Wrap Markdown lines to a width (by an estimated advance).
fn wrap_md(lines: Vec<MdLine>, max_chars: usize) -> Vec<MdLine> {
    let mut out = Vec::new();
    for l in lines {
        if l.kind == 10 || l.kind == 12 {
            out.push(l);
            continue;
        }
        let limit = if (1..=6).contains(&l.kind) {
            max_chars * 2 / 3
        } else {
            max_chars
        };
        let mut cur = MdLine {
            kind: l.kind,
            indent: l.indent,
            runs: Vec::new(),
        };
        let mut count = 0;
        for (text, st, col) in l.runs {
            let mut piece = String::new();
            for word in text.split_inclusive(' ') {
                let n = word.chars().count();
                if count + n > limit && count > 0 {
                    if !piece.is_empty() {
                        cur.runs.push((std::mem::take(&mut piece), st, col));
                    }
                    out.push(std::mem::replace(
                        &mut cur,
                        MdLine {
                            kind: if l.kind == 13 || l.kind == 11 {
                                0
                            } else {
                                l.kind
                            },
                            indent: l.indent + usize::from(l.kind == 13),
                            runs: Vec::new(),
                        },
                    ));
                    count = 0;
                }
                piece.push_str(word);
                count += n;
            }
            if !piece.is_empty() {
                cur.runs.push((piece, st, col));
            }
        }
        out.push(cur);
    }
    out
}

fn paint_markdown(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let Some(Content::Markdown(md)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let scroll = md.scroll;
    let Some(d) = wb.docs.get(&md.doc) else {
        label(
            p,
            Rect::new(rect.x + 20.0, rect.y + 20.0, rect.w, 22.0),
            tr("Das Dokument ist nicht mehr geöffnet."),
            m.ui,
            c.foreground_dim,
        );
        return;
    };
    let size = wb.settings.num("markdown.preview.fontSize").max(10.0) as f32;
    let lh_factor = wb.settings.num("markdown.preview.lineHeight").max(1.0) as f32;
    let width = (rect.w - 80.0).min(880.0);
    let left = rect.x + (rect.w - width) / 2.0;
    let lines = wrap_md(
        markdown_lines(&d.doc.text(), "", &wb.syn_theme),
        (width / (size * 0.5)) as usize,
    );
    let mut y = rect.y + 24.0 - scroll;
    for l in &lines {
        let h = match l.kind {
            1 => size * 2.6,
            2 => size * 2.1,
            3..=6 => size * 1.8,
            10 => size * 1.35,
            12 => size,
            _ => size * lh_factor,
        };
        if y + h > rect.y && y < rect.bottom() {
            paint_md_line(p, &c, &m, Rect::new(left, y, width, h), l, false);
            if l.kind == 1 || l.kind == 2 {
                draw::hline(p, left, y + h - 2.0, width, c.border);
            }
        }
        y += h;
    }
}

fn paint_diff(wb: &mut Workbench, p: &mut Painter<'_>, gi: usize, rect: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let Some(Content::Diff(d)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    let lh = m.line_h;
    let cw = wb.m.char_w;
    let first = (d.scroll / lh) as usize;
    let n = (rect.h / lh) as usize + 2;
    let half = rect.w / 2.0;
    let gut = 6.0 * cw;
    if d.side_by_side {
        for (k, (a, b, kind)) in d.rows.iter().enumerate().skip(first).take(n) {
            let y = rect.y + k as f32 * lh - d.scroll;
            let lr = Rect::new(rect.x, y, half - 1.0, lh);
            let rr = Rect::new(rect.x + half, y, half, lh);
            if *kind == 1 || *kind == 3 {
                draw::rect(p, lr, c.diff_removed_line);
            }
            if *kind == 2 || *kind == 3 {
                draw::rect(p, rr, c.diff_inserted_line);
            }
            if a.is_none() {
                draw::rect(p, lr, c.border.with_alpha(0x40));
            }
            if b.is_none() {
                draw::rect(p, rr, c.border.with_alpha(0x40));
            }
            let ty = y + ((lh - m.code.line_height()) / 2.0).floor();
            if let Some(i) = a {
                p.text_at(
                    lr.x + 4.0,
                    ty,
                    lr,
                    &format!("{:>4}", i + 1),
                    m.code,
                    c.line_number,
                );
                p.text_at(
                    lr.x + gut,
                    ty,
                    lr,
                    &d.left[*i].replace('\t', "    "),
                    m.code,
                    c.editor_fg,
                );
            }
            if let Some(i) = b {
                p.text_at(
                    rr.x + 4.0,
                    ty,
                    rr,
                    &format!("{:>4}", i + 1),
                    m.code,
                    c.line_number,
                );
                p.text_at(
                    rr.x + gut,
                    ty,
                    rr,
                    &d.right[*i].replace('\t', "    "),
                    m.code,
                    c.editor_fg,
                );
            }
        }
        draw::vline(p, rect.x + half - 1.0, rect.y, rect.h, c.border);
    } else {
        // Inline: removed lines then added lines.
        let mut lines: Vec<(u8, String, Option<usize>)> = Vec::new();
        for (a, b, kind) in &d.rows {
            match kind {
                0 => lines.push((0, d.right[b.unwrap_or(0)].clone(), *b)),
                _ => {
                    if let Some(i) = a {
                        lines.push((1, d.left[*i].clone(), None));
                    }
                    if let Some(i) = b {
                        lines.push((2, d.right[*i].clone(), Some(*i)));
                    }
                }
            }
        }
        for (k, (kind, text, num)) in lines.iter().enumerate().skip(first).take(n) {
            let y = rect.y + k as f32 * lh - d.scroll;
            let r = Rect::new(rect.x, y, rect.w, lh);
            match kind {
                1 => draw::rect(p, r, c.diff_removed_line),
                2 => draw::rect(p, r, c.diff_inserted_line),
                _ => {}
            }
            let ty = y + ((lh - m.code.line_height()) / 2.0).floor();
            if let Some(i) = num {
                p.text_at(
                    r.x + 4.0,
                    ty,
                    r,
                    &format!("{:>4}", i + 1),
                    m.code,
                    c.line_number,
                );
            }
            let sign = match kind {
                1 => "-",
                2 => "+",
                _ => " ",
            };
            p.text_at(r.x + gut - 2.0 * cw, ty, r, sign, m.code, c.foreground_dim);
            p.text_at(
                r.x + gut,
                ty,
                r,
                &text.replace('\t', "    "),
                m.code,
                c.editor_fg,
            );
        }
    }
}

fn paint_image(
    wb: &mut Workbench,
    p: &mut Painter<'_>,
    gi: usize,
    rect: Rect,
    c: &Colors,
    m: &Metrics,
) {
    let Some(Content::Image(img)) = wb.groups[gi].active_tab().map(|t| &t.content) else {
        return;
    };
    // Checkerboard behind transparent images.
    let s = 12.0;
    let mut yy = rect.y;
    let mut row = 0;
    while yy < rect.bottom() {
        let mut xx = rect.x + if row % 2 == 0 { 0.0 } else { s };
        while xx < rect.right() {
            draw::rect(
                p,
                Rect::new(xx, yy, s, s),
                c.editor_bg.mix(c.foreground, 0.04),
            );
            xx += 2.0 * s;
        }
        yy += s;
        row += 1;
    }
    if let Some(e) = &img.error {
        label(
            p,
            Rect::new(rect.x + 20.0, rect.y + 20.0, rect.w - 40.0, 22.0),
            e,
            m.ui,
            c.error,
        );
        return;
    }
    let Some(pm) = &img.image else {
        return;
    };
    let (w, h) = (img.size.0 as f32, img.size.1 as f32);
    let fit = ((rect.w - 40.0) / w).min((rect.h - 60.0) / h).min(1.0);
    let z = if img.zoom > 0.0 { img.zoom } else { fit };
    let dw = w * z;
    let dh = h * z;
    let r = Rect::new(
        rect.x + (rect.w - dw) / 2.0,
        rect.y + (rect.h - 30.0 - dh) / 2.0,
        dw,
        dh,
    );
    p.image(r, pm, 1.0);
    let info = format!("{} × {} · {:.0} %", img.size.0, img.size.1, z * 100.0);
    draw::label_center(
        p,
        Rect::new(rect.x, rect.bottom() - 28.0, rect.w, 24.0),
        &info,
        m.ui_small,
        c.foreground_dim,
    );
}

// --- input ---------------------------------------------------------------

pub fn pre_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some(tab) = wb.group_mut().active_tab_mut() else {
        return false;
    };
    match &mut tab.content {
        Content::Keybindings(ks) => {
            if let Some(id) = ks.recording.clone() {
                match k.keysym {
                    Keysym::ESCAPE => {
                        ks.recording = None;
                        ks.recorded.clear();
                    }
                    s if s.is_enter() && !ks.recorded.is_empty() => {
                        let chord = Chord(std::mem::take(&mut ks.recorded));
                        ks.recording = None;
                        save_binding(wb, &id, Some(&chord));
                    }
                    Keysym::BACKSPACE if ks.recorded.is_empty() => {
                        ks.recording = None;
                        save_binding(wb, &id, None);
                    }
                    _ => {
                        if let Some(st) = Stroke::from_event(k) {
                            if ks.recorded.len() >= 2 {
                                ks.recorded.clear();
                            }
                            ks.recorded.push(st);
                        }
                    }
                }
                return true;
            }
            let n = shown_commands(
                wb,
                &match &wb.group().active_tab().map(|t| &t.content) {
                    Some(Content::Keybindings(k)) => k.search.text.clone(),
                    _ => String::new(),
                },
            )
            .len();
            let Some(Content::Keybindings(ks)) =
                wb.group_mut().active_tab_mut().map(|t| &mut t.content)
            else {
                return false;
            };
            match k.keysym {
                Keysym::UP => ks.selected = ks.selected.saturating_sub(1),
                Keysym::DOWN => ks.selected = (ks.selected + 1).min(n.saturating_sub(1)),
                s if s.is_enter() => {
                    let q = ks.search.text.clone();
                    let sel = ks.selected;
                    let id = shown_commands(wb, &q)
                        .get(sel)
                        .map(|(c, _)| c.id.to_owned());
                    if let (Some(id), Some(Content::Keybindings(ks))) =
                        (id, wb.group_mut().active_tab_mut().map(|t| &mut t.content))
                    {
                        ks.recording = Some(id);
                    }
                }
                _ => {
                    if k.mods.ctrl && !matches!(k.keysym.letter(), Some('a' | 'c' | 'x' | 'v')) {
                        return false;
                    }
                    match ks.search.key(cx, k) {
                        Outcome::Changed => {
                            ks.selected = 0;
                            ks.scroll = 0.0;
                        }
                        Outcome::Ignored => return false,
                        _ => {}
                    }
                }
            }
            true
        }
        Content::Settings(s) => {
            if k.mods.ctrl && !matches!(k.keysym.letter(), Some('a' | 'c' | 'x' | 'v')) {
                return false;
            }
            match s.search.key(cx, k) {
                Outcome::Changed => {
                    s.scroll = 0.0;
                    true
                }
                Outcome::Ignored | Outcome::Cancel => false,
                _ => true,
            }
        }
        Content::Image(img) => {
            if k.mods.ctrl {
                return false;
            }
            match k.text.as_deref() {
                Some("+") => img.zoom = (if img.zoom > 0.0 { img.zoom } else { 1.0 }) * 1.25,
                Some("-") => img.zoom = (if img.zoom > 0.0 { img.zoom } else { 1.0 }) / 1.25,
                Some("0") => img.zoom = 0.0,
                Some("1") => img.zoom = 1.0,
                _ => return false,
            }
            true
        }
        Content::Diff(d) => {
            match k.keysym {
                Keysym::UP => d.scroll = (d.scroll - 20.0).max(0.0),
                Keysym::DOWN => d.scroll += 20.0,
                Keysym::PAGE_UP => d.scroll = (d.scroll - 400.0).max(0.0),
                Keysym::PAGE_DOWN => d.scroll += 400.0,
                _ => return false,
            }
            true
        }
        _ => false,
    }
}

pub fn key(_wb: &mut Workbench, _cx: &mut Cx<'_>, _k: &KeyEvent) -> bool {
    false
}

/// Write a binding to keybindings.json (None removes the defaults).
fn save_binding(wb: &mut Workbench, id: &str, chord: Option<&Chord>) {
    let path = wb.paths.keybindings();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "[]".into());
    let mut list = settings::parse_jsonc(&text)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let scope = commands::find(id)
        .map(|c| c.scope)
        .unwrap_or(commands::Scope::Global);
    let to_key = |c: &Chord| -> String {
        c.0.iter()
            .map(|s| {
                let mut p = Vec::new();
                if s.ctrl {
                    p.push("ctrl".to_owned());
                }
                if s.shift {
                    p.push("shift".to_owned());
                }
                if s.alt {
                    p.push("alt".to_owned());
                }
                if s.meta {
                    p.push("meta".to_owned());
                }
                p.push(s.key.clone());
                p.join("+")
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Remove the old defaults, add the new key.
    for old in wb.keymap.keys_for(id) {
        let k = to_key(old);
        if !list.iter().any(|v| {
            v.get("command").and_then(Value::as_str) == Some(&format!("-{id}"))
                && v.get("key").and_then(Value::as_str) == Some(&k)
        }) {
            list.push(serde_json::json!({"key": k, "command": format!("-{id}")}));
        }
    }
    if let Some(c) = chord {
        let mut e = serde_json::json!({"key": to_key(c), "command": id});
        let when = commands::when_of_scope(scope);
        if !when.is_empty() {
            e["when"] = Value::from(when);
        }
        list.push(e);
    }
    let out = serde_json::to_string_pretty(&Value::Array(list)).unwrap_or_else(|_| "[]".into());
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = crate::text::buffer::write_atomic(&path, format!("{out}\n").as_bytes()) {
        wb.error(tr!(
            "keybindings.json konnte nicht geschrieben werden: {e}",
            e = e
        ));
    }
    crate::wb::files::reload_config(wb);
}

pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    gi: usize,
    pos: Point,
    _button: MouseButton,
    clicks: u32,
    _mods: Modifiers,
) {
    let rect = crate::wb::tabs::content_rect(wb, gi);
    let hit = match wb.groups[gi].active_tab().map(|t| &t.content) {
        Some(Content::Welcome(w)) => w
            .hits
            .iter()
            .find(|(r, _)| r.contains(pos))
            .map(|(_, c)| c.clone()),
        Some(Content::Settings(s)) => s
            .hits
            .iter()
            .find(|(r, _)| r.contains(pos))
            .map(|(_, c)| c.clone()),
        Some(Content::Keybindings(k)) => {
            let jb = Rect::new(rect.right() - 40.0, rect.y + 15.0, 24.0, 24.0);
            if jb.contains(pos) {
                Some("workbench.action.openGlobalKeybindingsFile".to_owned())
            } else {
                let top = rect.y + 76.0;
                if pos.y > top {
                    let i = ((pos.y - top + k.scroll) / 26.0) as usize;
                    let q = k.search.text.clone();
                    if let Some(Content::Keybindings(k)) =
                        wb.groups[gi].active_tab_mut().map(|t| &mut t.content)
                    {
                        k.selected = i;
                    }
                    if clicks >= 2 {
                        let id = shown_commands(wb, &q).get(i).map(|(c, _)| c.id.to_owned());
                        if let (Some(id), Some(Content::Keybindings(k))) =
                            (id, wb.groups[gi].active_tab_mut().map(|t| &mut t.content))
                        {
                            k.recording = Some(id);
                            k.recorded.clear();
                        }
                    }
                }
                None
            }
        }
        _ => None,
    };
    if let Some(cmd) = hit {
        let (id, arg) = match cmd.split_once('|') {
            Some((i, a)) => (i.to_owned(), Some(Value::from(a))),
            None => (cmd, None),
        };
        wb.run(cx, &id, arg);
    }
}

pub fn drag(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn release(_wb: &mut Workbench, _cx: &mut Cx<'_>, _pos: Point) {}

pub fn scroll(wb: &mut Workbench, gi: usize, dy: f32) {
    let Some(tab) = wb.groups.get_mut(gi).and_then(|g| g.active_tab_mut()) else {
        return;
    };
    match &mut tab.content {
        Content::Welcome(w) => w.scroll = (w.scroll - dy).max(0.0),
        Content::Settings(s) => s.scroll = (s.scroll - dy).max(0.0),
        Content::Keybindings(k) => k.scroll = (k.scroll - dy).max(0.0),
        Content::Markdown(m) => m.scroll = (m.scroll - dy).max(0.0),
        Content::Diff(d) => d.scroll = (d.scroll - dy).max(0.0),
        Content::Image(i) => {
            let base = if i.zoom > 0.0 { i.zoom } else { 1.0 };
            i.zoom = (base * if dy > 0.0 { 1.1 } else { 1.0 / 1.1 }).clamp(0.05, 32.0);
        }
        _ => {}
    }
}

/// Commands of pages: choices and edits in the settings editor.
pub fn command(wb: &mut Workbench, _cx: &mut Cx<'_>, cmd: &str, a: Option<String>) {
    match cmd {
        "page.choice" => {
            let Some(key) = a else { return };
            let Some(def) = settings::def(&key) else {
                return;
            };
            let Kind::Choice(opts) = def.kind else { return };
            let cur = wb.settings.str(&key);
            let items = opts
                .iter()
                .map(|o| Item {
                    label: o.replace('\n', "\\n").replace('\r', "\\r"),
                    checked: *o == cur,
                    cmd: format!(
                        "settings.set|{key}={}",
                        serde_json::to_string(o).unwrap_or_default()
                    ),
                    ..Item::default()
                })
                .collect();
            quick::pick(wb, &humanize(&key).1, orbit_i18n::tr_text(def.desc), items);
        }
        "page.edit" => {
            let Some(key) = a else { return };
            let cur = match wb.settings.get(&key) {
                Value::String(s) => s,
                v => v.to_string(),
            };
            wb.edit_key = Some(key.clone());
            quick::prompt(wb, &humanize(&key).1, &key, &cur, "page.editDone");
        }
        "page.editDone" => {
            let (Some(key), Some(v)) = (wb.edit_key.take(), a) else {
                return;
            };
            let kind = settings::def(&key).map(|d| d.kind);
            let value = match kind {
                Some(Kind::Number) => match v.trim().parse::<f64>() {
                    Ok(n) => Value::from(n),
                    Err(_) => {
                        wb.error(tr!("„{v}“ ist keine Zahl.", v = v));
                        return;
                    }
                },
                _ => Value::from(v),
            };
            crate::wb::actions::set_setting(wb, &key, value);
        }
        _ => {}
    }
}
