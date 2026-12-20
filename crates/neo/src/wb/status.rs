// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The status bar.

use orbit_i18n::tr;
use orbit_kit::event::MouseButton;
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::Cx;

use crate::wb::draw::{self, line_text};
use crate::wb::{Content, Workbench};

struct ItemDef {
    icon: Option<&'static str>,
    text: String,
    cmd: String,
    tip: String,
}

fn item(icon: Option<&'static str>, text: String, cmd: &str, tip: String) -> ItemDef {
    ItemDef {
        icon,
        text,
        cmd: cmd.to_owned(),
        tip,
    }
}

fn items(wb: &Workbench) -> (Vec<ItemDef>, Vec<ItemDef>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    left.push(item(
        Some("star"),
        "MoritzEdit".into(),
        "workbench.action.showAbout",
        tr("MoritzEdit Neo").to_owned(),
    ));
    let st = &wb.git.status;
    if st.root.is_some() {
        let mut b = if st.branch.is_empty() {
            "HEAD".to_owned()
        } else {
            st.branch.clone()
        };
        let dirty = st
            .files
            .iter()
            .any(|f| f.work != '!' && f.work != '?' || f.staged());
        if dirty {
            b.push('*');
        }
        left.push(item(
            Some("branch"),
            b,
            "git.checkout",
            tr("Branch auschecken").to_owned(),
        ));
        let sync = if st.ahead > 0 || st.behind > 0 {
            format!("{}↓ {}↑", st.behind, st.ahead)
        } else {
            String::new()
        };
        let busy = wb.git.busy.is_some();
        left.push(item(
            Some(if busy { "refresh" } else { "sync" }),
            sync,
            "git.sync",
            tr("Änderungen synchronisieren").to_owned(),
        ));
    }
    let (e, w, _) = crate::wb::panel::counts(wb);
    left.push(item(
        None,
        format!("\u{0}{e}\u{1}{w}"),
        "workbench.actions.view.problems",
        tr("Probleme").to_owned(),
    ));
    if wb.debug.session_active() {
        left.push(item(
            Some("debug"),
            wb.debug.status_text(),
            "workbench.view.debug",
            tr("Debugsitzung").to_owned(),
        ));
    }
    let running: Vec<String> = wb
        .panel
        .terminals
        .iter()
        .filter(|t| t.task.is_some() && t.exited.is_none())
        .filter_map(|t| t.task.clone())
        .collect();
    if !running.is_empty() {
        left.push(item(
            Some("play"),
            running.join(", "),
            "workbench.action.terminal.toggleTerminal",
            tr("Laufende Aufgaben").to_owned(),
        ));
    }
    if let Some((msg, _)) = &wb.panel.status_text {
        left.push(item(None, msg.clone(), "", String::new()));
    }
    let servers: Vec<String> = wb
        .lsp
        .servers
        .values()
        .filter(|s| !s.progress.is_empty())
        .flat_map(|s| s.progress.values().cloned())
        .collect();
    if let Some(p) = servers.first() {
        left.push(item(Some("refresh"), p.clone(), "", String::new()));
    }
    // Right side.
    right.push(item(
        Some("bell"),
        String::new(),
        "notifications.show",
        tr("Benachrichtigungen").to_owned(),
    ));
    match wb.group().active_tab().map(|t| &t.content) {
        Some(Content::Text(v)) => {
            if let Some(d) = wb.docs.get(&v.doc) {
                let doc = &d.doc;
                let lang =
                    crate::lang::by_id(&doc.lang).map_or(doc.lang.clone(), |l| l.name.to_owned());
                right.push(item(
                    None,
                    lang,
                    "workbench.action.editor.changeLanguageMode",
                    tr("Sprachmodus auswählen").to_owned(),
                ));
                if !wb.lsp.for_lang(&doc.lang).is_empty() {
                    right.push(item(
                        Some("check"),
                        String::new(),
                        "lsp.status",
                        tr("Sprachserver läuft").to_owned(),
                    ));
                }
                right.push(item(
                    None,
                    doc.eol.label().to_owned(),
                    "workbench.action.editor.changeEOL",
                    tr("Zeilenendesequenz auswählen").to_owned(),
                ));
                let enc = if doc.encoding == encoding_rs::UTF_8 && doc.bom {
                    "UTF-8 BOM".to_owned()
                } else {
                    doc.encoding.name().to_owned()
                };
                right.push(item(
                    None,
                    enc,
                    "workbench.action.editor.changeEncoding",
                    tr("Codierung auswählen").to_owned(),
                ));
                let indent = if doc.insert_spaces {
                    tr!("Leerzeichen: {n}", n = doc.tab_size)
                } else {
                    tr!("Tabulatorgröße: {n}", n = doc.tab_size)
                };
                right.push(item(
                    None,
                    indent,
                    "editor.action.changeTabSize",
                    tr("Einzug auswählen").to_owned(),
                ));
                let p = v.primary_sel();
                let (l, col) = doc.pos_to_lc(p.head);
                let vcol = doc.visual_col(l, col);
                let mut pos = tr!("Zeile {l}, Spalte {c}", l = l + 1, c = vcol + 1);
                let selected: usize = v.sels.iter().map(|s| s.end() - s.start()).sum();
                if v.sels.len() > 1 {
                    pos = tr!(
                        "{n} Auswahlen ({m} Zeichen ausgewählt)",
                        n = v.sels.len(),
                        m = selected
                    );
                } else if selected > 0 {
                    pos.push_str(&tr!(" ({n} ausgewählt)", n = selected));
                }
                right.push(item(
                    None,
                    pos,
                    "workbench.action.gotoLine",
                    tr("Gehe zu Zeile/Spalte").to_owned(),
                ));
                if doc.readonly {
                    right.push(item(
                        Some("lock"),
                        String::new(),
                        "",
                        tr("Schreibgeschützt").to_owned(),
                    ));
                }
            }
        }
        Some(Content::Dual(d)) => {
            right.push(item(
                None,
                d.status_line(),
                "moritzedit.dualPane.help",
                tr("Zwei-Ordner-Ansicht").to_owned(),
            ));
        }
        _ => {}
    }
    if wb.zen {
        right.push(item(
            Some("zen"),
            String::new(),
            "workbench.action.toggleZenMode",
            tr("Zen-Modus").to_owned(),
        ));
    }
    (left, right)
}

pub fn paint(wb: &mut Workbench, p: &mut Painter<'_>) {
    let r = wb.regions.status;
    if r.h <= 0.0 {
        return;
    }
    let c = wb.colors.clone();
    let m = wb.m;
    let bg = if wb.debug.session_active() {
        c.status_debug
    } else if wb.folders.is_empty() {
        c.status_no_folder
    } else {
        c.status_bg
    };
    if bg == c.status_bg {
        draw::chrome(p, r, &c, bg);
    } else {
        draw::rect(p, r, bg);
    }
    let fg = if wb.debug.session_active() || wb.folders.is_empty() {
        c.button_fg
    } else {
        c.status_fg
    };
    let (left, right) = items(wb);
    let mut hits = Vec::new();
    let font = m.ui_small.size.max(12.0);
    let font = orbit_kit::text::FontSpec::ui(font);
    let mut x = r.x;
    for (i, it) in left.iter().enumerate() {
        let w = measure(p, it, font);
        let ir = Rect::new(x, r.y, w, r.h);
        if i == 0 {
            let look = p.theme().plastic(
                orbit_kit::theme::PlasticKind::Accent,
                orbit_kit::theme::VisualState::default(),
            );
            p.plastic(
                Rect::new(ir.x + 2.0, ir.y + 2.0, ir.w - 4.0, ir.h - 4.0),
                4.0,
                &look,
            );
        } else if ir.contains(wb.pointer) && !it.cmd.is_empty() {
            draw::rect(p, ir, c.status_hover);
        }
        let col = if i == 0 { c.button_fg } else { fg };
        draw_item(p, ir, it, font, col, &c);
        hits.push((ir, it.tip.clone(), it.cmd.clone()));
        x += w;
    }
    let mut x = r.right();
    for it in right.iter() {
        let w = measure(p, it, font);
        x -= w;
        let ir = Rect::new(x, r.y, w, r.h);
        if ir.contains(wb.pointer) && !it.cmd.is_empty() {
            draw::rect(p, ir, c.status_hover);
        }
        draw_item(p, ir, it, font, fg, &c);
        hits.push((ir, it.tip.clone(), it.cmd.clone()));
    }
    wb.status_hits = hits.iter().map(|(r, t, _)| (*r, t.clone())).collect();
    wb.status_cmds = hits.into_iter().map(|(r, _, c)| (r, c)).collect();
}

fn measure(p: &mut Painter<'_>, it: &ItemDef, font: orbit_kit::text::FontSpec) -> f32 {
    let mut w = 16.0;
    if it.icon.is_some() {
        w += 16.0;
        if !it.text.is_empty() {
            w += 4.0;
        }
    }
    if it.text.starts_with('\u{0}') {
        let (e, wn) = split_counts(&it.text);
        return w + 16.0 + 4.0 + p.measure(&e, font) + 8.0 + 16.0 + 4.0 + p.measure(&wn, font);
    }
    w + p.measure(&it.text, font)
}

fn split_counts(s: &str) -> (String, String) {
    let s = s.trim_start_matches('\u{0}');
    let mut parts = s.split('\u{1}');
    (
        parts.next().unwrap_or("0").to_owned(),
        parts.next().unwrap_or("0").to_owned(),
    )
}

fn draw_item(
    p: &mut Painter<'_>,
    r: Rect,
    it: &ItemDef,
    font: orbit_kit::text::FontSpec,
    fg: orbit_kit::theme::Rgba,
    c: &crate::colors::Colors,
) {
    let mut x = r.x + 8.0;
    if it.text.starts_with('\u{0}') {
        let (e, w) = split_counts(&it.text);
        draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), "error", fg);
        x += 20.0;
        let ew = p.measure(&e, font);
        line_text(p, x, r.y, r.h, r, &e, font, fg);
        x += ew + 8.0;
        draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), "warning", fg);
        x += 20.0;
        line_text(p, x, r.y, r.h, r, &w, font, fg);
        let _ = c;
        return;
    }
    if let Some(icon) = it.icon {
        draw::icon16(p, Rect::new(x, r.y, 16.0, r.h), icon, fg);
        x += 20.0;
    }
    if !it.text.is_empty() {
        line_text(p, x, r.y, r.h, r, &it.text, font, fg);
    }
}

pub fn press(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, _button: MouseButton) {
    let hit = wb
        .status_cmds
        .iter()
        .find(|(r, _)| r.contains(pos))
        .map(|(_, c)| c.clone());
    if let Some(cmd) = hit.filter(|c| !c.is_empty()) {
        wb.run(cx, &cmd, None);
    }
}
