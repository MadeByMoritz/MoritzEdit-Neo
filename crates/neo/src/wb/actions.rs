// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What every command does.

use std::path::{Path, PathBuf};

use orbit_i18n::tr;
use orbit_kit::Cx;
use serde_json::Value;

use crate::text::buffer::Sel;
use crate::text::edit::{self, Edit};
use crate::text::EditKind;
use crate::wb::editor_input::{self, apply};
use crate::wb::panel::PanelTab;
use crate::wb::quick::{self, Item};
use crate::wb::{
    dual, files, lsp_ui, overlay, pages, scm, search, terminal, Content, Focus, View, Workbench,
};

fn arg_str(a: &Option<Value>) -> Option<String> {
    match a {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => None,
    }
}

/// Run an editing operation on the active text editor.
fn with_edit(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    f: impl FnOnce(&crate::text::Document, &[Sel]) -> Edit,
) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let e = f(&d.doc, &v.sels);
    apply(wb, cx, e);
}

fn show_view(wb: &mut Workbench, v: View) {
    wb.view = v;
    wb.sidebar_visible = true;
    wb.focus = Focus::Sidebar;
}

pub fn run(wb: &mut Workbench, cx: &mut Cx<'_>, cmd: &str, args: Option<Value>) {
    let a = arg_str(&args);
    tracing::debug!("command {cmd} {a:?}");
    match cmd {
        // --- quick input ------------------------------------------------
        "workbench.action.showCommands" => quick::open(wb, ">"),
        "workbench.action.quickOpen" => quick::open(wb, a.as_deref().unwrap_or("")),
        "workbench.action.gotoLine" => quick::open(wb, ":"),
        "workbench.action.gotoSymbol" => quick::open(wb, "@"),
        "workbench.action.showAllSymbols" => quick::open(wb, "#"),
        "workbench.action.quickOpenView" => view_picker(wb),
        "workbench.action.showAllEditors"
        | "workbench.action.quickOpenPreviousRecentlyUsedEditorInGroup"
        | "workbench.action.quickOpenLeastRecentlyUsedEditorInGroup" => editors_picker(
            wb,
            cmd == "workbench.action.quickOpenPreviousRecentlyUsedEditorInGroup",
        ),
        "quickopen.open" => {
            if let Some(s) = a {
                let (path, pos) = files::split_position(&s);
                files::open_path(wb, cx, &path, false, pos);
                wb.focus = Focus::Editor;
            }
        }
        "editor.gotoLine" => {
            if let Some(l) = a.and_then(|s| s.parse::<usize>().ok()) {
                if let Some((v, d)) = wb.active_text() {
                    let p = d.doc.line_start(l);
                    v.set_sels(vec![Sel::caret(p)], &d.doc);
                    v.reveal_center = true;
                    v.reveal(&d.doc, 0);
                }
                wb.focus = Focus::Editor;
            }
        }
        "workbench.action.openRecent" => recent_picker(wb),
        "recent.open" => {
            if let Some(s) = a {
                let p = PathBuf::from(s);
                if p.is_dir() {
                    files::open_folder(wb, cx, p);
                } else {
                    files::open_path(wb, cx, &p, false, None);
                }
            }
        }
        // --- files -------------------------------------------------------
        "workbench.action.files.newUntitledFile" => files::new_untitled(wb, cx, None),
        "workbench.action.files.newFile" => {
            quick::prompt(wb, tr("Neue Datei"), tr("Dateiname"), "", "files.newNamed")
        }
        "files.newNamed" => {
            if let Some(name) = a.filter(|n| !n.is_empty()) {
                let dir = wb
                    .folder()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()));
                let p = if name.starts_with('/') {
                    PathBuf::from(&name)
                } else {
                    dir.join(&name)
                };
                files::create_file(wb, cx, &p);
            }
        }
        "workbench.action.newWindow" => files::spawn_window(None),
        "workbench.action.files.openFile" => files::dialog(wb, false),
        "workbench.action.files.openFolder" => files::dialog(wb, true),
        "workbench.action.addRootFolder" => files::dialog_add(wb),
        "files.dialog.pick" => files::dialog_pick(wb, cx, a.unwrap_or_default()),
        "files.dialog.addPick" => {
            if let Some(p) = a {
                wb.add_folder(PathBuf::from(p));
            }
        }
        "workbench.action.closeFolder" => files::close_folder(wb, cx),
        "workbench.action.files.save" => files::save_active(wb, cx, false, true),
        "workbench.action.files.saveWithoutFormatting" => files::save_active(wb, cx, false, false),
        "workbench.action.files.saveAs" => files::save_active(wb, cx, true, true),
        "files.saveAsPath" => files::save_as_path(wb, cx, a.unwrap_or_default()),
        "workbench.action.files.saveAll" => files::save_all(wb, cx),
        "workbench.action.files.revert" => files::revert_active(wb, cx),
        "workbench.action.closeActiveEditor" => {
            let gi = wb.active_group;
            let ti = wb.groups[gi].active;
            if wb.groups[gi].tabs.is_empty() && wb.groups.len() > 1 {
                wb.groups.remove(gi);
                wb.active_group = wb.active_group.min(wb.groups.len() - 1);
            } else {
                files::close_tab(wb, cx, gi, ti, false);
            }
        }
        "tabs.close" => {
            let gi = wb.active_group;
            if let Some(i) = a.and_then(|s| s.parse::<usize>().ok()) {
                files::close_tab(wb, cx, gi, i, false);
            }
        }
        "workbench.action.closeAllEditors" => files::close_many(wb, cx, None, |_, _, _| true),
        "workbench.action.closeEditorsInGroup" => {
            let gi = wb.active_group;
            files::close_many(wb, cx, Some(gi), |_, _, _| true);
        }
        "workbench.action.closeOtherEditors" => {
            let gi = wb.active_group;
            let act = wb.groups[gi].active;
            files::close_many(wb, cx, Some(gi), move |_, i, _| i != act);
        }
        "workbench.action.closeEditorsToTheRight" => {
            let gi = wb.active_group;
            let act = wb.groups[gi].active;
            files::close_many(wb, cx, Some(gi), move |_, i, _| i > act);
        }
        "workbench.action.closeUnmodifiedEditors" => {
            files::close_many(wb, cx, Some(wb.active_group), |_, _, dirty| !dirty)
        }
        "workbench.action.reopenClosedEditor" => {
            if let Some(p) = wb.closed.pop() {
                files::open_path(wb, cx, &p, false, None);
            }
        }
        "workbench.action.keepEditor" => {
            if let Some(t) = wb.group_mut().active_tab_mut() {
                t.preview = false;
            }
        }
        "workbench.action.pinEditor" | "workbench.action.unpinEditor" => {
            let pin = cmd == "workbench.action.pinEditor";
            let g = wb.group_mut();
            let i = g.active;
            if let Some(t) = g.tabs.get_mut(i) {
                t.pinned = pin;
                t.preview = false;
            }
            if pin && i < g.tabs.len() {
                // Pinned tabs move to the front.
                let t = g.tabs.remove(i);
                let pos = g.tabs.iter().take_while(|t| t.pinned).count();
                g.tabs.insert(pos, t);
                g.active = pos;
            }
        }
        "workbench.action.closeWindow" | "workbench.action.quit" => {
            if files::request_quit(wb, cx) {
                if let Some(b) = &wb.bridge {
                    b.rt(|rt| rt.quit());
                }
            }
        }
        "quit.now" => {
            files::save_session(wb);
            wb.lsp.shutdown_all();
            if let Some(b) = &wb.bridge {
                b.rt(|rt| rt.quit());
            }
        }
        "workbench.action.files.copyPathOfActiveFile" | "copyFilePath" => {
            let p = a.map(PathBuf::from).or_else(|| wb.active_path());
            if let Some(p) = p {
                cx.set_clipboard(p.display().to_string());
            }
        }
        "workbench.action.files.copyRelativePathOfActiveFile" | "copyRelativeFilePath" => {
            let p = a.map(PathBuf::from).or_else(|| wb.active_path());
            if let Some(p) = p {
                let rel = wb
                    .folder()
                    .and_then(|f| p.strip_prefix(f).ok())
                    .map_or(p.clone(), Path::to_path_buf);
                cx.set_clipboard(rel.display().to_string());
            }
        }
        "revealFileInOS" => {
            let p = a
                .map(PathBuf::from)
                .or_else(|| wb.active_path())
                .or_else(|| wb.folder().map(Path::to_path_buf));
            if let Some(p) = p {
                let dir = if p.is_dir() {
                    p
                } else {
                    p.parent().map(Path::to_path_buf).unwrap_or(p)
                };
                editor_input::open_url(&dir.display().to_string());
            }
        }
        "workbench.files.action.showActiveFileInExplorer" => {
            if let Some(p) = wb.active_path() {
                show_view(wb, View::Explorer);
                wb.explorer.reveal(&p);
                crate::wb::sidebar::ensure_visible(wb);
            }
        }
        "workbench.files.action.compareWithSaved" => pages::compare_with_saved(wb, cx),
        "workbench.files.action.compareFileWith" => quick::open(wb, ""),
        "explorer.selectForCompare" => wb.compare_with = a.map(PathBuf::from),
        "explorer.compareSelected" => {
            if let (Some(base), Some(other)) = (wb.compare_with.clone(), a.map(PathBuf::from)) {
                pages::open_diff_files(wb, cx, &base, &other);
            } else {
                wb.info(tr("Zuerst eine Datei „Für Vergleich auswählen“."));
            }
        }
        "workbench.action.files.toggleAutoSave" => {
            let on = wb.settings.str("files.autoSave") != "off";
            let v = if on { "off" } else { "afterDelay" };
            set_setting(wb, "files.autoSave", Value::from(v));
        }
        "workbench.action.reloadWindow" => {
            files::save_session(wb);
            files::spawn_window(wb.folder().map(Path::to_path_buf));
            if let Some(b) = &wb.bridge {
                b.rt(|rt| rt.quit());
            }
        }
        // --- explorer --------------------------------------------------------
        "explorer.newFile" | "explorer.newFolder" => {
            files::begin_new(wb, cmd == "explorer.newFolder")
        }
        "explorer.rename" => files::begin_rename(wb),
        "explorer.delete" => files::delete_selected(wb, cx, false),
        "explorer.deleteConfirmed" => files::delete_selected(wb, cx, true),
        "explorer.deletePermanently" => files::delete_permanently(wb, cx),
        "explorer.copy" | "explorer.cut" => {
            let sel = wb.explorer.selection();
            wb.explorer.clipboard = Some((sel.clone(), cmd == "explorer.cut"));
            let uris: Vec<String> = sel.iter().map(|p| crate::services::lsp::uri(p)).collect();
            cx.set_clipboard(
                sel.iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            let _ = uris;
        }
        "explorer.paste" => files::paste_files(wb, cx),
        "explorer.openToSide" => {
            if let Some(p) = a {
                run(wb, cx, "workbench.action.splitEditor", None);
                files::open_path(wb, cx, Path::new(&p), false, None);
            }
        }
        "explorer.openInTerminal" => {
            if let Some(p) = a.map(PathBuf::from) {
                let d = if p.is_dir() {
                    p
                } else {
                    p.parent().map(Path::to_path_buf).unwrap_or(p)
                };
                crate::wb::panel::new_terminal(wb, Some(d), None, None, &[]);
            }
        }
        "explorer.openInDual" => {
            if let Some(p) = a.map(PathBuf::from) {
                dual::open_at(wb, cx, &p);
            }
        }
        "explorer.findInFolder" => {
            if let Some(p) = a {
                let rel = wb
                    .folder()
                    .and_then(|f| {
                        Path::new(&p)
                            .strip_prefix(f)
                            .ok()
                            .map(|r| r.display().to_string())
                    })
                    .unwrap_or(p);
                show_view(wb, View::Search);
                wb.search.include.set(&rel);
                wb.search.show_details = true;
                wb.search.focus = 0;
            }
        }
        "workbench.files.action.collapseExplorerFolders" => wb.explorer.collapse_all(),
        "workbench.files.action.refreshFilesExplorer" => {
            wb.explorer.reload();
            wb.refresh_git();
        }
        // --- clipboard and history -----------------------------------------
        "undo" | "redo" => {
            if wb.focus == Focus::Sidebar && wb.view == View::Search {
                return;
            }
            let Some((v, d)) = wb.active_text() else {
                if let Some(dp) = wb.active_dual() {
                    let _ = dp;
                }
                return;
            };
            let r = if cmd == "undo" {
                d.doc.undo()
            } else {
                d.doc.redo()
            };
            if let Some(sels) = r {
                v.sels = sels;
                v.clamp(&d.doc);
                v.reveal(&d.doc, 0);
                let id = v.doc;
                // Other views only need valid positions.
                for g in &mut wb.groups {
                    for t in &mut g.tabs {
                        if let Content::Text(ov) = &mut t.content {
                            if ov.doc == id {
                                if let Some(dd) = wb.docs.get(&id) {
                                    ov.clamp(&dd.doc);
                                }
                            }
                        }
                    }
                }
                editor_input::after_change(wb, cx, id);
            }
        }
        "editor.action.clipboardCopyAction" | "editor.action.clipboardCutAction" => {
            let cut = cmd == "editor.action.clipboardCutAction";
            if let Some((v, _)) = wb.active_text() {
                v.select_mode = false;
            }
            if wb.focus == Focus::Panel {
                terminal::copy(wb, cx);
                return;
            }
            if wb.focus == Focus::Sidebar && wb.view == View::Explorer {
                run(
                    wb,
                    cx,
                    if cut { "explorer.cut" } else { "explorer.copy" },
                    None,
                );
                return;
            }
            if wb.active_dual().is_some() {
                return;
            }
            let empty_clip = wb.settings.bool("editor.emptySelectionClipboard");
            let Some((v, d)) = wb.active_text() else {
                if let Some(t) = pages::copy_text(wb) {
                    cx.set_clipboard(t);
                }
                return;
            };
            let (text, whole) = edit::copy_text(&d.doc, &v.sels);
            if whole && !empty_clip {
                return;
            }
            cx.set_clipboard(text);
            if cut {
                if whole {
                    with_edit(wb, cx, edit::delete_lines);
                } else {
                    with_edit(wb, cx, |d, s| {
                        edit::replace_selections(d, s, &[String::new()], EditKind::Deleting)
                    });
                }
            }
        }
        "editor.action.clipboardPasteAction" => {
            let Some(text) = cx.clipboard() else {
                return;
            };
            if wb.focus == Focus::Panel {
                terminal::paste(wb, cx, &text);
                return;
            }
            if wb.focus == Focus::Sidebar && wb.view == View::Explorer {
                run(wb, cx, "explorer.paste", None);
                return;
            }
            paste_text(wb, cx, &text);
        }
        "editor.action.selectAll" => {
            if let Some((v, d)) = wb.active_text() {
                let n = d.doc.len_chars();
                v.set_sels(vec![Sel::new(0, n)], &d.doc);
            } else if wb.active_dual().is_some() {
                dual::select_all(wb);
            }
        }
        // --- find ------------------------------------------------------
        "actions.find" | "editor.action.startFindReplaceAction" => {
            if wb.focus == Focus::Panel && wb.panel.tab == PanelTab::Terminal {
                return;
            }
            if wb.active_dual().is_some() {
                run(wb, cx, "moritzedit.dualPane.search", None);
                return;
            }
            editor_input::open_find(wb, cmd == "editor.action.startFindReplaceAction");
            wb.focus = Focus::Editor;
        }
        "editor.action.nextMatchFindAction" => editor_input::find_step(wb, true),
        "editor.action.previousMatchFindAction" => editor_input::find_step(wb, false),
        "editor.action.nextSelectionMatchFindAction" => {
            if let Some((v, d)) = wb.active_text() {
                let p = v.primary_sel();
                let t = if p.is_empty() {
                    edit::word_at(&d.doc, p.head).map(|(a, b)| d.doc.slice(a, b))
                } else {
                    Some(d.doc.slice(p.start(), p.end()))
                };
                if let Some(t) = t {
                    v.find.query.set(&t);
                    v.find.key.0 = -1;
                }
            }
            editor_input::find_step(wb, true);
        }
        "workbench.action.findInFiles" | "workbench.action.replaceInFiles" => {
            let seed = wb.active_text().and_then(|(v, d)| {
                let p = v.primary_sel();
                (!p.is_empty())
                    .then(|| d.doc.slice(p.start(), p.end()))
                    .filter(|s| !s.contains('\n'))
            });
            show_view(wb, View::Search);
            if let Some(s) = seed.or(a) {
                wb.search.query.set(&s);
            }
            wb.search.query.select_all();
            wb.search.replace_visible =
                cmd == "workbench.action.replaceInFiles" || wb.search.replace_visible;
            wb.search.focus = 0;
            search::start(wb);
        }
        // --- comments, lines, selections --------------------------------------
        "editor.action.commentLine" => with_edit(wb, cx, edit::toggle_line_comment),
        "editor.action.addCommentLine" => {
            with_edit(wb, cx, |d, s| {
                let e = edit::toggle_line_comment(d, s);
                // Only adding: skip if the toggle would remove.
                let removes = e.changes.iter().all(|c| c.text.is_empty());
                if removes {
                    Edit {
                        changes: Vec::new(),
                        sels: s.to_vec(),
                        kind: EditKind::Other,
                    }
                } else {
                    e
                }
            });
        }
        "editor.action.removeCommentLine" => {
            with_edit(wb, cx, |d, s| {
                let e = edit::toggle_line_comment(d, s);
                let removes = e.changes.iter().all(|c| c.text.is_empty());
                if removes {
                    e
                } else {
                    Edit {
                        changes: Vec::new(),
                        sels: s.to_vec(),
                        kind: EditKind::Other,
                    }
                }
            });
        }
        "editor.action.blockComment" => with_edit(wb, cx, edit::toggle_block_comment),
        "editor.action.copyLinesUpAction" => with_edit(wb, cx, |d, s| edit::copy_lines(d, s, true)),
        "editor.action.copyLinesDownAction" | "editor.action.duplicateSelection" => {
            let sel_nonempty = wb
                .active_text()
                .is_some_and(|(v, _)| v.sels.iter().any(|s| !s.is_empty()));
            if cmd == "editor.action.duplicateSelection" && sel_nonempty {
                with_edit(wb, cx, |d, s| {
                    let changes = s
                        .iter()
                        .map(|x| crate::text::Change::insert(x.end(), d.slice(x.start(), x.end())))
                        .collect::<Vec<_>>();
                    let after = s.to_vec();
                    Edit {
                        changes,
                        sels: after,
                        kind: EditKind::Other,
                    }
                });
            } else {
                with_edit(wb, cx, |d, s| edit::copy_lines(d, s, false));
            }
        }
        "editor.action.moveLinesUpAction" => with_edit(wb, cx, |d, s| edit::move_lines(d, s, true)),
        "editor.action.moveLinesDownAction" => {
            with_edit(wb, cx, |d, s| edit::move_lines(d, s, false))
        }
        "editor.action.deleteLines" => with_edit(wb, cx, edit::delete_lines),
        "moritzedit.chooseKeymap" => {
            let cur = wb.settings.str("moritzedit.keymap");
            let items = vec![
                Item {
                    label: tr("VS Code").to_owned(),
                    detail: tr("Strg+O öffnet, Strg+X schneidet aus, Strg+W schließt, Strg+F sucht.")
                        .to_owned(),
                    cmd: "moritzedit.setKeymap|vscode".into(),
                    checked: cur == "vscode",
                    ..Item::default()
                },
                Item {
                    label: tr("mzed").to_owned(),
                    detail: tr("Strg+O speichert unter, Strg+X schließt, Strg+K schneidet die Zeile aus, Strg+W sucht, Strg+A beginnt eine Auswahl.")
                        .to_owned(),
                    cmd: "moritzedit.setKeymap|mzed".into(),
                    checked: cur == "mzed",
                    ..Item::default()
                },
            ];
            quick::pick(wb, tr("Tastenbelegung im Editor"), "", items);
        }
        "moritzedit.setKeymap" => {
            if let Some(k) = a.filter(|k| k == "vscode" || k == "mzed") {
                set_setting(wb, "moritzedit.keymap", Value::from(k.clone()));
                wb.status_message(tr!("Tastenbelegung: {k}", k = k));
            }
        }
        "moritzedit.selectionMode" => {
            let Some((v, d)) = wb.active_text() else {
                return;
            };
            if v.select_mode {
                // Twice: everything.
                v.select_mode = false;
                let n = d.doc.len_chars();
                v.set_sels(vec![Sel::new(0, n)], &d.doc);
            } else {
                v.select_mode = true;
                wb.status_message(
                    tr("Auswahl: Pfeiltasten erweitern sie, Strg+C kopiert, Strg+K schneidet aus, Esc beendet.")
                        .to_owned(),
                );
            }
        }
        "moritzedit.cutLine" => cut_line(wb, cx),
        "moritzedit.insertFile" => match a {
            Some(path) if !path.is_empty() => {
                let path = PathBuf::from(path.trim());
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        with_edit(wb, cx, |d, s| {
                            edit::replace_selections(d, s, &[text], EditKind::Other)
                        });
                    }
                    Err(e) => wb.error(tr!("Datei konnte nicht gelesen werden: {e}", e = e)),
                }
            }
            _ => {
                let dir = wb
                    .active_path()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .or_else(|| wb.folder().map(Path::to_path_buf))
                    .map(|p| format!("{}/", p.display()))
                    .unwrap_or_default();
                quick::prompt(
                    wb,
                    tr("Datei einfügen"),
                    tr("Pfad der Datei"),
                    &dir,
                    "moritzedit.insertFile",
                );
            }
        },
        "moritzedit.toggleLineNumbers" => {
            let on = wb.settings.str("editor.lineNumbers") != "off";
            set_setting(
                wb,
                "editor.lineNumbers",
                Value::from(if on { "off" } else { "on" }),
            );
        }
        "cursorEnd" | "cursorHome" => {
            let sym = if cmd == "cursorEnd" {
                orbit_kit::event::Keysym::END
            } else {
                orbit_kit::event::Keysym::HOME
            };
            let k = orbit_kit::event::KeyEvent::press(sym, orbit_kit::event::Modifiers::default());
            editor_input::key(wb, cx, &k);
        }
        "type" => {
            // VS Code's {"text": …}, used by keybindings and extensions.
            let text = args
                .as_ref()
                .and_then(|v| v.get("text"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or(a);
            if let Some(t) = text {
                let t = t.replace("\\n", "\n").replace("\\t", "\t");
                // Line breaks indent like the Enter key.
                for (i, part) in t.split('\n').enumerate() {
                    if i > 0 {
                        files::guess_languages(wb);
                        with_edit(wb, cx, |d, s| edit::newline(d, s));
                    }
                    if !part.is_empty() {
                        editor_input::type_text(wb, cx, part);
                    }
                }
            }
        }
        "editor.action.insertLineAfter" => with_edit(wb, cx, |d, s| edit::insert_line(d, s, false)),
        "editor.action.insertLineBefore" => with_edit(wb, cx, |d, s| edit::insert_line(d, s, true)),
        "editor.action.joinLines" => with_edit(wb, cx, edit::join_lines),
        "editor.action.transpose" => with_edit(wb, cx, edit::transpose),
        "editor.action.indentLines" => with_edit(wb, cx, edit::indent_lines),
        "editor.action.outdentLines" => with_edit(wb, cx, edit::outdent_lines),
        "editor.action.trimTrailingWhitespace" => with_edit(wb, cx, edit::trim_trailing_whitespace),
        "editor.action.transformToUppercase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, |t| t.to_uppercase()))
        }
        "editor.action.transformToLowercase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, |t| t.to_lowercase()))
        }
        "editor.action.transformToTitlecase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, edit::title_case))
        }
        "editor.action.transformToSnakecase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, edit::snake_case))
        }
        "editor.action.transformToCamelcase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, edit::camel_case))
        }
        "editor.action.transformToPascalcase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, edit::pascal_case))
        }
        "editor.action.transformToKebabcase" => {
            with_edit(wb, cx, |d, s| edit::transform(d, s, edit::kebab_case))
        }
        "editor.action.sortLinesAscending" => with_edit(wb, cx, |d, s| {
            edit::transform_lines(d, s, |mut v| {
                v.sort();
                v
            })
        }),
        "editor.action.sortLinesDescending" => with_edit(wb, cx, |d, s| {
            edit::transform_lines(d, s, |mut v| {
                v.sort();
                v.reverse();
                v
            })
        }),
        "editor.action.removeDuplicateLines" => with_edit(wb, cx, |d, s| {
            edit::transform_lines(d, s, |v| {
                let mut seen = std::collections::HashSet::new();
                v.into_iter().filter(|l| seen.insert(l.clone())).collect()
            })
        }),
        "editor.action.reverseLines" => with_edit(wb, cx, |d, s| {
            edit::transform_lines(d, s, |mut v| {
                v.reverse();
                v
            })
        }),
        "editor.action.indentationToSpaces" | "editor.action.indentationToTabs" => {
            let to_spaces = cmd == "editor.action.indentationToSpaces";
            with_edit(wb, cx, |d, s| {
                let tab = d.tab_size.max(1);
                let all = vec![Sel::new(0, d.len_chars())];
                let mut e = edit::transform_lines(d, &all, |v| {
                    v.into_iter()
                        .map(|l| {
                            let lead: String =
                                l.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                            let mut w = 0;
                            for c in lead.chars() {
                                w += if c == '\t' { tab - w % tab } else { 1 };
                            }
                            let new_lead = if to_spaces {
                                " ".repeat(w)
                            } else {
                                format!("{}{}", "\t".repeat(w / tab), " ".repeat(w % tab))
                            };
                            format!("{new_lead}{}", &l[lead.len()..])
                        })
                        .collect()
                });
                e.sels = s.to_vec();
                e
            });
            if let Some((_, d)) = wb.active_text() {
                d.doc.insert_spaces = to_spaces;
            }
        }
        "editor.action.indentUsingSpaces" | "editor.action.indentUsingTabs" => {
            let spaces = cmd == "editor.action.indentUsingSpaces";
            if let Some((_, d)) = wb.active_text() {
                d.doc.insert_spaces = spaces;
            }
            tab_size_picker(wb);
        }
        "editor.action.changeTabSize" => indentation_picker(wb),
        "tabsize.set" => {
            if let Some(n) = a.and_then(|s| s.parse::<usize>().ok()) {
                if let Some((_, d)) = wb.active_text() {
                    d.doc.tab_size = n.clamp(1, 16);
                    d.doc.version += 1;
                }
            }
        }
        "indent.spaces" | "indent.tabs" => {
            if let Some((_, d)) = wb.active_text() {
                d.doc.insert_spaces = cmd == "indent.spaces";
            }
            tab_size_picker(wb);
        }
        "editor.action.detectIndentation" => {
            if let Some((_, d)) = wb.active_text() {
                let (s, n) = crate::text::buffer::detect_indent(&d.doc.rope);
                if let Some(s) = s {
                    d.doc.insert_spaces = s;
                }
                if let Some(n) = n {
                    d.doc.tab_size = n;
                }
            }
        }
        "editor.action.reindentlines" => with_edit(wb, cx, |d, s| {
            // Re-indent by bracket depth.
            let unit = d.indent_unit();
            let all = vec![Sel::new(0, d.len_chars())];
            let depth = std::cell::Cell::new(0i32);
            let mut e = edit::transform_lines(d, &all, |v| {
                v.into_iter()
                    .map(|l| {
                        let t = l.trim_start();
                        if t.starts_with(['}', ']', ')']) {
                            depth.set((depth.get() - 1).max(0));
                        }
                        let out = if t.is_empty() {
                            String::new()
                        } else {
                            format!("{}{t}", unit.repeat(depth.get() as usize))
                        };
                        for ch in t.chars() {
                            match ch {
                                '{' | '[' | '(' => depth.set(depth.get() + 1),
                                '}' | ']' | ')' => depth.set((depth.get() - 1).max(0)),
                                _ => {}
                            }
                        }
                        out
                    })
                    .collect()
            });
            e.sels = s.to_vec();
            e
        }),
        "editor.action.removeBrackets" => with_edit(wb, cx, |d, s| {
            let mut changes = Vec::new();
            for x in s {
                if let Some((o, c)) = edit::enclosing_brackets(d, x.head, x.head) {
                    changes.push(crate::text::Change::delete(o, o + 1));
                    changes.push(crate::text::Change::delete(c, c + 1));
                }
            }
            let after = crate::text::buffer::map_sels(&changes, s);
            Edit {
                changes,
                sels: after,
                kind: EditKind::Other,
            }
        }),
        "editor.action.jumpToBracket" | "editor.action.selectToBracket" => {
            let select = cmd == "editor.action.selectToBracket";
            if let Some((v, d)) = wb.active_text() {
                let new: Vec<Sel> = v
                    .sels
                    .iter()
                    .map(|s| {
                        let target = edit::matching_bracket(&d.doc, s.head)
                            .or_else(|| edit::enclosing_brackets(&d.doc, s.head, s.head))
                            .map(|(a, b)| if a == s.head || a + 1 == s.head { b } else { a });
                        match target {
                            Some(t) if select => Sel::new(s.head.min(t), s.head.max(t) + 1),
                            Some(t) => Sel::caret(t),
                            None => *s,
                        }
                    })
                    .collect();
                v.set_sels(new, &d.doc);
                v.reveal(&d.doc, 0);
            }
        }
        "editor.action.smartSelect.expand" => {
            if let Some((v, d)) = wb.active_text() {
                v.expand_selection(&d.doc);
            }
        }
        "editor.action.smartSelect.shrink" => {
            if let Some((v, d)) = wb.active_text() {
                v.shrink_selection(&d.doc);
            }
        }
        "editor.action.insertCursorAbove" | "editor.action.insertCursorBelow" => {
            if wb.focus == Focus::Panel {
                return;
            }
            if let Some((v, d)) = wb.active_text() {
                v.add_cursor_vertical(&d.doc, cmd == "editor.action.insertCursorAbove");
                v.reveal(&d.doc, 0);
            }
        }
        "editor.action.insertCursorAtEndOfEachLineSelected" => {
            if let Some((v, d)) = wb.active_text() {
                v.cursors_at_line_ends(&d.doc);
            }
        }
        "editor.action.addSelectionToNextFindMatch"
        | "editor.action.moveSelectionToNextFindMatch" => {
            if let Some((v, d)) = wb.active_text() {
                v.add_next_occurrence(&d.doc, cmd == "editor.action.moveSelectionToNextFindMatch");
                v.reveal(&d.doc, 0);
            }
        }
        "editor.action.addSelectionToPreviousFindMatch" => {
            if let Some((v, d)) = wb.active_text() {
                v.add_next_occurrence(&d.doc, false);
            }
        }
        "editor.action.selectHighlights" | "editor.action.changeAll" => {
            if let Some((v, d)) = wb.active_text() {
                v.select_all_occurrences(&d.doc);
            }
        }
        "cursorUndo" => {
            if let Some((v, d)) = wb.active_text() {
                v.cursor_undo(&d.doc);
                v.reveal(&d.doc, 0);
            }
        }
        "cursorRedo" => {
            if let Some((v, d)) = wb.active_text() {
                v.cursor_redo(&d.doc);
            }
        }
        "expandLineSelection" => {
            if let Some((v, d)) = wb.active_text() {
                v.expand_line_selection(&d.doc);
                v.reveal(&d.doc, 0);
            }
        }
        "removeSecondaryCursors" => {
            if let Some((v, d)) = wb.active_text() {
                let p = v.primary_sel();
                v.set_sels(vec![p], &d.doc);
            }
        }
        "editor.action.toggleColumnSelection" => {
            wb.info(tr(
                "Spaltenauswahl: Umschalt+Alt ziehen oder Strg+Umschalt+Alt mit Pfeiltasten.",
            ));
        }
        // --- folding -----------------------------------------------------
        c if c.starts_with("editor.fold")
            || c.starts_with("editor.unfold")
            || c == "editor.toggleFold" =>
        {
            fold_command(wb, c)
        }
        // --- view toggles ------------------------------------------------------
        "editor.action.toggleWordWrap" => {
            let lang = wb.active_text().map(|(_, d)| d.doc.lang.clone());
            let cur = wb.settings.str("editor.wordWrap");
            let _ = lang;
            set_setting(
                wb,
                "editor.wordWrap",
                Value::from(if cur == "off" { "on" } else { "off" }),
            );
        }
        "editor.action.toggleMinimap" => toggle_bool(wb, "editor.minimap.enabled"),
        "editor.action.toggleStickyScroll" => toggle_bool(wb, "editor.stickyScroll.enabled"),
        "editor.action.toggleRenderWhitespace" => {
            let cur = wb.settings.str("editor.renderWhitespace");
            set_setting(
                wb,
                "editor.renderWhitespace",
                Value::from(if cur == "all" { "selection" } else { "all" }),
            );
        }
        "breadcrumbs.toggle" => toggle_bool(wb, "breadcrumbs.enabled"),
        "editor.action.toggleTabFocusMode" => {
            wb.info(tr(
                "Tab-Fokusmodus: Tab bewegt jetzt den Fokus nicht; die Taste fügt wie gewohnt ein.",
            ));
        }
        "editor.action.fontZoomIn"
        | "editor.action.fontZoomOut"
        | "editor.action.fontZoomReset" => {
            wb.editor_zoom = match cmd {
                "editor.action.fontZoomIn" => wb.editor_zoom + 1.0,
                "editor.action.fontZoomOut" => wb.editor_zoom - 1.0,
                _ => 0.0,
            };
            wb.apply_settings();
        }
        "workbench.action.zoomIn" | "workbench.action.zoomOut" | "workbench.action.zoomReset" => {
            let z = match cmd {
                "workbench.action.zoomIn" => wb.zoom + 1.0,
                "workbench.action.zoomOut" => wb.zoom - 1.0,
                _ => 0.0,
            };
            set_setting(wb, "window.zoomLevel", Value::from(z as f64));
            if let Some(b) = &wb.bridge {
                let (win, factor) = (b.win, 1.2f32.powf(z));
                b.rt(move |rt| {
                    if let Some(app) = rt.ui(win) {
                        app.set_content_zoom(factor);
                    }
                });
            }
        }
        "workbench.action.toggleSidebarVisibility" => wb.sidebar_visible = !wb.sidebar_visible,
        "workbench.action.toggleSidebarPosition" => {
            let v = if wb.sidebar_right { "left" } else { "right" };
            set_setting(wb, "workbench.sideBar.location", Value::from(v));
        }
        "workbench.action.togglePanel" => {
            wb.panel.visible = !wb.panel.visible;
            wb.focus = if wb.panel.visible {
                Focus::Panel
            } else {
                Focus::Editor
            };
            if wb.panel.visible
                && wb.panel.tab == PanelTab::Terminal
                && wb.panel.terminals.is_empty()
            {
                crate::wb::panel::new_terminal(wb, None, None, None, &[]);
            }
        }
        "workbench.action.toggleMaximizedPanel" => {
            wb.panel.visible = true;
            wb.panel.maximized = !wb.panel.maximized;
        }
        "workbench.action.toggleStatusbarVisibility" => {
            toggle_bool(wb, "workbench.statusBar.visible")
        }
        "workbench.action.toggleActivityBarVisibility" => {
            let v = if wb.activity_visible {
                "hidden"
            } else {
                "default"
            };
            set_setting(wb, "workbench.activityBar.location", Value::from(v));
        }
        "workbench.action.toggleMenuBar" => {
            let v = if wb.menu_visible { "hidden" } else { "classic" };
            set_setting(wb, "window.menuBarVisibility", Value::from(v));
            wb.menus_flag = true;
        }
        "workbench.action.toggleFullScreen" => {
            wb.fullscreen = !wb.fullscreen;
            if let Some(b) = &wb.bridge {
                let (win, fs) = (b.win, wb.fullscreen);
                b.rt(move |rt| rt.set_fullscreen(win, fs));
            }
        }
        "workbench.action.toggleZenMode" => {
            wb.zen = !wb.zen;
            if let Some(b) = &wb.bridge {
                let (win, fs) = (b.win, wb.zen);
                b.rt(move |rt| rt.set_fullscreen(win, fs));
            }
            wb.centered = wb.zen;
        }
        "workbench.action.toggleCenteredLayout" => wb.centered = !wb.centered,
        "workbench.view.explorer" => show_view(wb, View::Explorer),
        "workbench.view.search" => {
            show_view(wb, View::Search);
            wb.search.focus = 0;
        }
        "workbench.view.scm" => {
            show_view(wb, View::Scm);
            wb.refresh_git();
        }
        "workbench.view.debug" => show_view(wb, View::Debug),
        "outline.focus" => {
            show_view(wb, View::Explorer);
            wb.explorer
                .collapsed
                .insert(crate::wb::explorer::Section::Outline as u8 | 0x80);
        }
        "timeline.focus" => {
            show_view(wb, View::Explorer);
            wb.explorer
                .collapsed
                .insert(crate::wb::explorer::Section::Timeline as u8 | 0x80);
            scm::load_timeline(wb);
        }
        "workbench.actions.view.problems" => toggle_panel_tab(wb, PanelTab::Problems),
        "workbench.action.output.toggleOutput" => toggle_panel_tab(wb, PanelTab::Output),
        "workbench.debug.action.toggleRepl" => toggle_panel_tab(wb, PanelTab::DebugConsole),
        "output.clear" => {
            let ch = wb.panel.channel;
            if let Some(c) = wb.panel.channels.get_mut(ch) {
                c.1.clear();
            }
        }
        "output.pickChannel" => {
            let items = wb
                .panel
                .channels
                .iter()
                .enumerate()
                .map(|(i, (n, _))| Item {
                    label: n.clone(),
                    cmd: format!("output.channel|{i}"),
                    checked: i == wb.panel.channel,
                    ..Item::default()
                })
                .collect();
            quick::pick(wb, tr("Ausgabekanal"), "", items);
        }
        "output.channel" => {
            if let Some(i) = a.and_then(|s| s.parse().ok()) {
                wb.panel.channel = i;
                wb.panel.tab = PanelTab::Output;
                wb.panel.visible = true;
                wb.panel.output_follow = true;
            }
        }
        "debugConsole.clear" => wb.panel.console.clear(),
        "problems.collapseAll" => {
            let all: Vec<PathBuf> = crate::wb::panel::all_problems(wb)
                .into_iter()
                .map(|(p, _)| p)
                .collect();
            wb.panel.collapsed_files = all;
        }
        "notifications.show" => {
            if wb.notes.is_empty() {
                wb.status_message(tr("Keine neuen Benachrichtigungen").to_owned());
            }
            for n in &mut wb.notes {
                n.sticky = true;
            }
        }
        // --- editor groups --------------------------------------------------
        "workbench.action.splitEditor" | "workbench.action.splitEditorDown" => {
            files::split(wb, cx, cmd == "workbench.action.splitEditor")
        }
        "workbench.action.toggleEditorGroupLayout" => wb.groups_horizontal = !wb.groups_horizontal,
        "workbench.action.joinAllGroups" => files::join_groups(wb),
        "workbench.action.focusFirstEditorGroup"
        | "workbench.action.focusSecondEditorGroup"
        | "workbench.action.focusThirdEditorGroup" => {
            let i = match cmd {
                "workbench.action.focusFirstEditorGroup" => 0,
                "workbench.action.focusSecondEditorGroup" => 1,
                _ => 2,
            };
            if i < wb.groups.len() {
                wb.active_group = i;
            } else if i == wb.groups.len() {
                files::split(wb, cx, wb.groups_horizontal);
            }
            wb.focus = Focus::Editor;
        }
        "workbench.action.focusActiveEditorGroup" => wb.focus = Focus::Editor,
        "workbench.action.focusSideBar" => {
            wb.sidebar_visible = true;
            wb.focus = Focus::Sidebar;
        }
        "workbench.action.moveEditorToNextGroup" | "workbench.action.moveEditorToPreviousGroup" => {
            files::move_to_group(wb, cmd == "workbench.action.moveEditorToNextGroup");
        }
        "workbench.action.moveEditorLeftInGroup" | "workbench.action.moveEditorRightInGroup" => {
            let g = wb.group_mut();
            let i = g.active;
            let j = if cmd.ends_with("LeftInGroup") {
                i.checked_sub(1)
            } else {
                (i + 1 < g.tabs.len()).then_some(i + 1)
            };
            if let Some(j) = j {
                g.tabs.swap(i, j);
                g.active = j;
            }
        }
        "workbench.action.nextEditor" | "workbench.action.previousEditor" => {
            let next = cmd == "workbench.action.nextEditor";
            let g = wb.group_mut();
            let n = g.tabs.len();
            if n > 0 {
                g.active = if next {
                    (g.active + 1) % n
                } else {
                    (g.active + n - 1) % n
                };
                g.touch();
            }
        }
        c if c.starts_with("workbench.action.openEditorAtIndex") => {
            let i: usize = c
                .trim_start_matches("workbench.action.openEditorAtIndex")
                .parse()
                .unwrap_or(1);
            let g = wb.group_mut();
            if i >= 1 && i <= g.tabs.len() {
                g.active = i - 1;
                g.touch();
            }
        }
        "workbench.action.lastEditorInGroup" => {
            let g = wb.group_mut();
            if !g.tabs.is_empty() {
                g.active = g.tabs.len() - 1;
            }
        }
        "editors.activate" => {
            if let Some((g, t)) = a.and_then(|s| {
                let (g, t) = s.split_once(':')?;
                Some((g.parse::<usize>().ok()?, t.parse::<usize>().ok()?))
            }) {
                if g < wb.groups.len() && t < wb.groups[g].tabs.len() {
                    wb.active_group = g;
                    wb.groups[g].active = t;
                    wb.groups[g].touch();
                    wb.focus = Focus::Editor;
                }
            }
        }
        // --- navigation ----------------------------------------------------
        "workbench.action.navigateBack" | "workbench.action.navigateForward" => {
            files::navigate(wb, cx, cmd == "workbench.action.navigateBack")
        }
        "workbench.action.navigateToLastEditLocation" => {
            if let Some((p, pos)) = wb.last_edit.clone() {
                files::open_path(wb, cx, &p, false, None);
                if let Some((v, d)) = wb.active_text() {
                    v.set_sels(vec![Sel::caret(pos)], &d.doc);
                    v.reveal_center = true;
                }
            }
        }
        // --- markdown and pages ----------------------------------------------
        "markdown.showPreview" | "markdown.showPreviewToSide" => {
            pages::open_markdown(wb, cx, cmd == "markdown.showPreviewToSide")
        }
        "workbench.action.openSettings" => pages::open_settings(wb, cx, a),
        "workbench.action.openSettingsJson" => files::open_settings_json(wb, cx),
        "workbench.action.openWorkspaceSettingsFile" => {
            if let Some(f) = wb.folder().map(Path::to_path_buf) {
                let p = f.join(".vscode/settings.json");
                if !p.exists() {
                    let _ = std::fs::create_dir_all(f.join(".vscode"));
                    let _ = std::fs::write(&p, "{\n}\n");
                }
                files::open_path(wb, cx, &p, false, None);
            } else {
                wb.info(tr(
                    "Arbeitsbereichseinstellungen brauchen einen geöffneten Ordner.",
                ));
            }
        }
        "workbench.action.openDefaultSettings" => {
            files::new_untitled(
                wb,
                cx,
                Some(("jsonc", crate::settings::Settings::defaults_json())),
            );
            if let Some((_, d)) = wb.active_text() {
                d.doc.readonly = true;
                d.doc.mark_saved();
            }
        }
        "workbench.action.openGlobalKeybindings" | "workbench.action.keybindingsReference" => {
            pages::open_keybindings(wb, cx)
        }
        "workbench.action.openGlobalKeybindingsFile" => files::open_keybindings_json(wb, cx),
        "workbench.action.openSnippets" => files::open_snippets(wb, cx),
        "workbench.action.selectTheme" => theme_picker(wb),
        "theme.set" => {
            if let Some(t) = a {
                set_setting(wb, "workbench.colorTheme", Value::from(t));
            }
        }
        "settings.set" => {
            if let Some(s) = a {
                if let Some((k, v)) = s.split_once('=') {
                    let val = serde_json::from_str(v).unwrap_or(Value::from(v));
                    set_setting(wb, k, val);
                }
            }
        }
        "settings.reset" => {
            if let Some(k) = a {
                let _ = wb.settings.set_user(&wb.paths, &k, None);
                wb.apply_settings();
            }
        }
        "moritzedit.changeLanguage" => {
            let next = if orbit_i18n::language() == orbit_i18n::Language::German {
                "en"
            } else {
                "de"
            };
            set_setting(wb, "moritzedit.language", Value::from(next));
            wb.menus_flag = true;
            wb.status_message(tr("Sprache: Deutsch").to_owned());
        }
        "workbench.action.openWelcome" => pages::open_welcome(wb, cx),
        "workbench.action.showInteractivePlayground" => pages::open_playground(wb, cx),
        "workbench.action.showAbout" => {
            overlay::ask(
                wb,
                3,
                "MoritzEdit Neo",
                &tr!(
                    "Version {v}\nEin Code-Editor im Stil von VS Code, gebaut mit Orbit Kit.\nSchriften: Moritz Beat, Moritz Code, Moritz Rhythm, Moritz Pulse.\nLizenz: Moritz Open License (MOL) 1.0",
                    v = crate::VERSION
                ),
                vec![(tr("OK").to_owned(), String::new())],
            );
        }
        "workbench.action.toggleDevTools" => {
            let ms = wb.frame_ms;
            let docs = wb.docs.len();
            let servers = wb.lsp.servers.len();
            wb.info(tr!(
                "Letztes Bild: {ms} ms · Dokumente: {d} · Sprachserver: {s}",
                ms = format!("{ms:.1}"),
                d = docs,
                s = servers
            ));
        }
        // --- language features --------------------------------------------------
        "workbench.action.editor.changeLanguageMode" => language_picker(wb),
        "lang.set" => {
            if let Some(id) = a {
                files::set_language(wb, &id);
            }
        }
        "workbench.action.editor.changeEOL" => {
            let cur = wb.active_text().map(|(_, d)| d.doc.eol);
            let items = vec![
                Item {
                    label: "LF".into(),
                    cmd: "eol.set|lf".into(),
                    checked: cur == Some(crate::text::Eol::Lf),
                    ..Item::default()
                },
                Item {
                    label: "CRLF".into(),
                    cmd: "eol.set|crlf".into(),
                    checked: cur == Some(crate::text::Eol::CrLf),
                    ..Item::default()
                },
            ];
            quick::pick(wb, tr("Zeilenendesequenz auswählen"), "", items);
        }
        "eol.set" => {
            if let Some((_, d)) = wb.active_text() {
                let new = if a.as_deref() == Some("crlf") {
                    crate::text::Eol::CrLf
                } else {
                    crate::text::Eol::Lf
                };
                if d.doc.eol != new {
                    d.doc.eol = new;
                    // Changing the line ending counts as a change.
                    let n = d.doc.len_chars();
                    let s = vec![Sel::caret(0)];
                    let t = d.doc.text();
                    d.doc.apply(
                        vec![crate::text::Change::new(0, n, t)],
                        &s,
                        &s,
                        EditKind::Other,
                    );
                }
            }
        }
        "workbench.action.editor.changeEncoding" => encoding_picker(wb, false),
        "encoding.reopen" => encoding_picker(wb, true),
        "encoding.set" | "encoding.reopenWith" => {
            let reopen = cmd == "encoding.reopenWith";
            if let Some(label) = a {
                if let Some(enc) =
                    encoding_rs::Encoding::for_label(label.trim_end_matches(" BOM").as_bytes())
                {
                    let bom = label.ends_with(" BOM");
                    if reopen {
                        files::reopen_with(wb, cx, enc);
                    } else if let Some((_, d)) = wb.active_text() {
                        d.doc.encoding = enc;
                        d.doc.bom = bom;
                        d.doc.mark_saved();
                        d.doc.version += 1;
                        let s = vec![Sel::caret(0)];
                        d.doc.apply(
                            vec![crate::text::Change::insert(0, "")],
                            &s,
                            &s,
                            EditKind::Other,
                        );
                    }
                }
            }
        }
        "editor.action.triggerSuggest" => {
            if let Some(id) = wb.active_doc_id() {
                lsp_ui::request_completion(wb, cx, id, None);
            }
        }
        "editor.action.triggerParameterHints" => {
            if let Some(id) = wb.active_doc_id() {
                lsp_ui::request_signature(wb, id);
            }
        }
        "editor.action.showHover" => {
            if let Some((v, d)) = wb.active_text() {
                let pos = v.primary_sel().head;
                let (x, y) = v.pos_to_xy(&d.doc, pos);
                let id = v.doc;
                lsp_ui::request_hover(wb, id, pos, orbit_kit::geom::Point::new(x, y));
            }
        }
        "editor.action.revealDefinition"
        | "editor.action.goToDeclaration"
        | "editor.action.goToTypeDefinition"
        | "editor.action.goToImplementation"
        | "editor.action.goToReferences"
        | "references-view.findReferences"
        | "editor.action.revealDefinitionAside"
        | "editor.action.peekDefinition" => {
            let method = match cmd {
                "editor.action.goToDeclaration" => "textDocument/declaration",
                "editor.action.goToTypeDefinition" => "textDocument/typeDefinition",
                "editor.action.goToImplementation" => "textDocument/implementation",
                "editor.action.goToReferences" | "references-view.findReferences" => {
                    "textDocument/references"
                }
                _ => "textDocument/definition",
            };
            if let Some(id) = wb.active_doc_id() {
                lsp_ui::goto(
                    wb,
                    cx,
                    id,
                    method,
                    cmd == "editor.action.revealDefinitionAside",
                    cmd == "editor.action.peekDefinition",
                );
            }
        }
        "location.open" => {
            if let Some(s) = a {
                let (p, pos) = files::split_position(&s);
                files::open_path(wb, cx, &p, false, pos);
                wb.focus = Focus::Editor;
            }
        }
        "editor.action.rename" => lsp_ui::start_rename(wb),
        "rename.apply" => lsp_ui::apply_rename(wb, a.unwrap_or_default()),
        "editor.action.formatDocument" | "editor.action.formatSelection" => {
            if let Some(id) = wb.active_doc_id() {
                lsp_ui::format(wb, id, cmd == "editor.action.formatSelection", false);
            }
        }
        "editor.action.quickFix"
        | "editor.action.sourceAction"
        | "editor.action.organizeImports" => {
            if let Some(id) = wb.active_doc_id() {
                lsp_ui::code_actions(
                    wb,
                    id,
                    if cmd == "editor.action.organizeImports" {
                        Some("source.organizeImports")
                    } else {
                        None
                    },
                );
            }
        }
        "codeAction.apply" => {
            lsp_ui::apply_code_action(wb, cx, a.and_then(|s| s.parse().ok()).unwrap_or(0))
        }
        "editor.action.marker.next"
        | "editor.action.marker.prev"
        | "editor.action.marker.nextInFiles"
        | "editor.action.marker.prevInFiles" => {
            lsp_ui::next_problem(
                wb,
                cx,
                cmd.ends_with("next") || cmd.ends_with("nextInFiles"),
            );
        }
        "editor.action.openLink" => {
            if let Some((v, d)) = wb.active_text() {
                if let Some(u) = editor_input::link_at(&d.doc, v.primary_sel().head) {
                    editor_input::open_url(&u);
                }
            }
        }
        "editor.action.insertSnippet" => lsp_ui::snippet_picker(wb),
        "snippet.insert" => {
            if let Some(body) = a {
                editor_input::insert_snippet(wb, cx, &body, 0);
            }
        }
        "editor.action.restartLanguageServer" => lsp_ui::restart(wb),
        "lsp.status" => lsp_ui::status(wb),
        "editor.emmet.action.expandAbbreviation" => lsp_ui::emmet(wb, cx),
        // --- run, debug, tasks -------------------------------------------------
        "workbench.action.debug.start" | "workbench.action.debug.run" => {
            lsp_ui::start_debug(wb, cx, cmd == "workbench.action.debug.run", a)
        }
        "workbench.action.debug.stop" => lsp_ui::stop_debug(wb),
        "workbench.action.debug.restart" => {
            lsp_ui::stop_debug(wb);
            lsp_ui::start_debug(wb, cx, false, None);
        }
        "workbench.action.debug.continue"
        | "workbench.action.debug.pause"
        | "workbench.action.debug.stepOver"
        | "workbench.action.debug.stepInto"
        | "workbench.action.debug.stepOut" => lsp_ui::debug_step(wb, cmd),
        "editor.debug.action.toggleBreakpoint" => {
            if let Some((v, d)) = wb.active_text() {
                let line = d.doc.char_to_line(v.primary_sel().head);
                if let Some(p) = d.doc.path.clone() {
                    lsp_ui::toggle_breakpoint(wb, &p, line);
                }
            }
        }
        "editor.debug.action.conditionalBreakpoint" => quick::prompt(
            wb,
            tr("Bedingter Haltepunkt"),
            tr("Ausdruck, der wahr sein muss"),
            "",
            "breakpoint.condition",
        ),
        "breakpoint.condition" => {
            if let Some((v, d)) = wb.active_text() {
                let line = d.doc.char_to_line(v.primary_sel().head);
                if let Some(p) = d.doc.path.clone() {
                    lsp_ui::set_breakpoint(wb, &p, line, a.unwrap_or_default());
                }
            }
        }
        "workbench.debug.viewlet.action.removeAllBreakpoints" => {
            wb.breakpoints.clear();
            lsp_ui::sync_breakpoints(wb);
        }
        "workbench.debug.viewlet.action.enableAllBreakpoints"
        | "workbench.debug.viewlet.action.disableAllBreakpoints" => {
            let on = cmd.contains("enable");
            for list in wb.breakpoints.values_mut() {
                for b in list.iter_mut() {
                    b.1 = on;
                }
            }
            lsp_ui::sync_breakpoints(wb);
        }
        "debug.addConfiguration" | "workbench.action.debug.configure" => {
            lsp_ui::open_launch_json(wb, cx)
        }
        "editor.debug.action.runToCursor" => lsp_ui::run_to_cursor(wb),
        "workbench.action.tasks.runTask" => lsp_ui::task_picker(wb, None),
        "workbench.action.tasks.build" => lsp_ui::task_picker(wb, Some("build")),
        "workbench.action.tasks.test" => lsp_ui::task_picker(wb, Some("test")),
        "task.run" => lsp_ui::run_task_by_label(wb, cx, a.unwrap_or_default()),
        "workbench.action.tasks.reRunTask" => {
            if let Some(t) = wb.tasks.last.clone() {
                lsp_ui::run_task(wb, cx, t);
            }
        }
        "workbench.action.tasks.terminate" => {
            let ids: Vec<u64> = wb
                .panel
                .terminals
                .iter()
                .filter(|t| t.task.is_some() && t.exited.is_none())
                .map(|t| t.id)
                .collect();
            for id in ids {
                terminal::close(wb, id);
            }
        }
        "workbench.action.tasks.configureTaskRunner" => lsp_ui::open_tasks_json(wb, cx),
        "workbench.action.terminal.runActiveFile" => lsp_ui::run_active_file(wb, cx),
        "workbench.action.terminal.runSelectedText" => {
            let text = wb.active_text().map(|(v, d)| {
                let p = v.primary_sel();
                if p.is_empty() {
                    d.doc.line(d.doc.char_to_line(p.head))
                } else {
                    d.doc.slice(p.start(), p.end())
                }
            });
            if let Some(t) = text {
                if wb.panel.terminals.is_empty() {
                    crate::wb::panel::new_terminal(wb, None, None, None, &[]);
                }
                wb.panel.visible = true;
                wb.panel.tab = PanelTab::Terminal;
                terminal::sync(wb, cx, false);
                terminal::send_text(wb, cx, &format!("{t}\n"));
            }
        }
        // --- terminal -----------------------------------------------------
        "workbench.action.terminal.toggleTerminal" => {
            if wb.panel.visible && wb.panel.tab == PanelTab::Terminal && wb.focus == Focus::Panel {
                wb.panel.visible = false;
                wb.focus = Focus::Editor;
            } else {
                wb.panel.visible = true;
                wb.panel.tab = PanelTab::Terminal;
                wb.focus = Focus::Panel;
                if wb.panel.terminals.is_empty() {
                    crate::wb::panel::new_terminal(wb, None, None, None, &[]);
                }
            }
        }
        "workbench.action.terminal.new" | "workbench.action.terminal.split" => {
            let cwd = a.map(PathBuf::from);
            crate::wb::panel::new_terminal(wb, cwd, None, None, &[]);
        }
        "workbench.action.terminal.kill" => {
            if let Some(id) = terminal::active(wb).map(|t| t.id) {
                terminal::close(wb, id);
            }
            if wb.panel.terminals.is_empty() {
                wb.panel.visible = false;
                wb.focus = Focus::Editor;
            }
        }
        "workbench.action.terminal.clear" => terminal::send_text(wb, cx, "\x0c"),
        "workbench.action.terminal.copySelection" => {
            terminal::copy(wb, cx);
        }
        "workbench.action.terminal.paste" => {
            if let Some(t) = cx.clipboard() {
                terminal::paste(wb, cx, &t);
            }
        }
        "workbench.action.terminal.selectAll" => terminal::select_all(wb, cx),
        "workbench.action.terminal.focusFind" => {
            let last = wb.panel.term_find.clone();
            crate::wb::quick::prompt(
                wb,
                tr("Im Terminal suchen"),
                tr("Suchbegriff"),
                &last,
                "workbench.action.terminal.findNext",
            );
        }
        "workbench.action.terminal.findNext" | "workbench.action.terminal.findPrevious" => {
            let back = cmd.ends_with("Previous");
            match a.filter(|s| !s.is_empty()) {
                Some(needle) => {
                    wb.panel.term_find = needle.to_owned();
                    if !terminal::find_fresh(wb, cx, &needle) {
                        wb.status_message(tr!("„{n}“ nicht gefunden", n = needle));
                    }
                }
                None => {
                    let needle = wb.panel.term_find.clone();
                    if !needle.is_empty() && !terminal::find_next(wb, cx, &needle, back) {
                        wb.status_message(tr!("„{n}“ nicht gefunden", n = needle));
                    }
                }
            }
        }
        "workbench.action.terminal.hideFind" => terminal::clear_search(wb, cx),
        "workbench.action.terminal.sendSequence" => {
            // VS Code passes {"text": …}; a plain string works too.
            let text = args
                .as_ref()
                .and_then(|v| v.get("text"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or(a);
            if let Some(text) = text {
                let text = text.replace("\\n", "\n").replace("\\r", "\r");
                terminal::sync(wb, cx, false);
                terminal::send_text(wb, cx, &text);
            }
        }
        "moritzedit.openKometSettings" => {
            if let Some(path) = komet::config::default_path() {
                if !path.exists() {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(&path, komet::config::DEFAULT_FILE);
                }
                files::open_path(wb, cx, &path, false, None);
                wb.focus = Focus::Editor;
            }
        }
        "workbench.action.terminal.focusNext" | "workbench.action.terminal.focusPrevious" => {
            let n = wb.panel.terminals.len();
            if n > 0 {
                wb.panel.active_term = if cmd.ends_with("Next") {
                    (wb.panel.active_term + 1) % n
                } else {
                    (wb.panel.active_term + n - 1) % n
                };
            }
        }
        "workbench.action.terminal.scrollUp" | "workbench.action.terminal.scrollDown" => {
            let d = if cmd.ends_with("Up") { 1 } else { -1 };
            terminal::scroll_lines(wb, cx, d);
        }
        "workbench.action.terminal.scrollToTop" | "workbench.action.terminal.scrollToBottom" => {
            terminal::scroll_end(wb, cx, cmd.ends_with("Top"));
        }
        "workbench.action.terminal.openNativeConsole" => {
            let dir = wb
                .active_path()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .or_else(|| wb.folder().map(Path::to_path_buf));
            files::external_terminal(dir);
        }
        // --- git -----------------------------------------------------------
        c if c.starts_with("git.") => scm::command(wb, cx, c, a),
        // --- dual pane --------------------------------------------------------
        c if c.starts_with("moritzedit.dualPane.") => dual::command(wb, cx, c, a),
        // --- search view --------------------------------------------------------
        c if c.starts_with("search.") => search::command(wb, cx, c, a),
        // --- pages --------------------------------------------------------------
        c if c.starts_with("page.") => pages::command(wb, cx, c, a),
        "save.dont" => files::close_without_saving(wb, cx, a),
        "save.then.close" => files::save_then_close(wb, cx, a),
        "file.reload" => files::reload_from_disk(wb, cx, a),
        "file.keepMine" => {
            if let Some((_, d)) = wb.active_text() {
                d.doc.conflict = false;
            }
        }
        "" => {}
        other => {
            tracing::warn!("unknown command {other}");
            wb.status_message(tr!("Befehl „{c}“ nicht gefunden.", c = other));
        }
    }
}

/// Paste: one line per caret when the counts match.
pub fn paste_text(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    if wb.active_dual().is_some() {
        return;
    }
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let texts = if v.sels.len() > 1 && lines.len() == v.sels.len() {
        lines
    } else if v.sels.iter().all(Sel::is_empty)
        && text.ends_with('\n')
        && !d.doc.lang.is_empty()
        && v.sels.len() == 1
        && text.matches('\n').count() == 1
        && false
    {
        vec![text.to_owned()]
    } else {
        vec![text.replace("\r\n", "\n")]
    };
    let e = edit::replace_selections(&d.doc, &v.sels, &texts, EditKind::Other);
    apply(wb, cx, e);
    if wb.settings.bool("editor.formatOnPaste") {
        if let Some(id) = wb.active_doc_id() {
            lsp_ui::format(wb, id, false, false);
        }
    }
}

pub fn set_setting(wb: &mut Workbench, key: &str, value: Value) {
    if let Err(e) = wb.settings.set_user(&wb.paths, key, Some(value)) {
        wb.error(tr!(
            "Einstellungen konnten nicht gespeichert werden: {e}",
            e = e
        ));
    }
    wb.apply_settings();
    if key == "workbench.colorTheme" {
        wb.update_terminal_colors();
    }
    if key == "moritzedit.keymap" {
        files::reload_config(wb);
    }
}

fn toggle_bool(wb: &mut Workbench, key: &str) {
    let v = !wb.settings.bool(key);
    set_setting(wb, key, Value::from(v));
}

fn toggle_panel_tab(wb: &mut Workbench, tab: PanelTab) {
    if wb.panel.visible && wb.panel.tab == tab {
        wb.panel.visible = false;
        wb.focus = Focus::Editor;
    } else {
        wb.panel.visible = true;
        wb.panel.tab = tab;
        wb.focus = Focus::Panel;
    }
}

fn fold_command(wb: &mut Workbench, cmd: &str) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let line = d.doc.char_to_line(v.primary_sel().head);
    match cmd {
        "editor.fold" => v.fold_at(&d.doc, line, false),
        "editor.unfold" => v.unfold_at(&d.doc, line, false),
        "editor.toggleFold" => {
            if v.folds.iter().any(|(a, _)| *a == line) {
                v.unfold_at(&d.doc, line, false);
            } else {
                v.fold_at(&d.doc, line, false);
            }
        }
        "editor.foldRecursively" => v.fold_at(&d.doc, line, true),
        "editor.unfoldRecursively" => v.unfold_at(&d.doc, line, true),
        "editor.foldAll" => v.fold_all(&d.doc, None),
        "editor.unfoldAll" => v.unfold_all(),
        "editor.foldAllBlockComments" => v.fold_all(&d.doc, None),
        c if c.starts_with("editor.foldLevel") => {
            let lv = c
                .trim_start_matches("editor.foldLevel")
                .parse()
                .unwrap_or(1);
            v.fold_all(&d.doc, Some(lv));
        }
        _ => {}
    }
}

fn theme_picker(wb: &mut Workbench) {
    let cur = wb.settings.str("workbench.colorTheme");
    let items = crate::colors::THEMES
        .iter()
        .map(|(n, k)| Item {
            label: (*n).to_owned(),
            description: match k {
                crate::colors::Kind::Dark => tr("dunkel").to_owned(),
                crate::colors::Kind::Light => tr("hell").to_owned(),
                crate::colors::Kind::HighContrast => tr("hoher Kontrast").to_owned(),
            },
            cmd: format!("theme.set|{n}"),
            checked: *n == cur,
            ..Item::default()
        })
        .collect();
    quick::pick(
        wb,
        tr("Farbdesign auswählen"),
        tr("Mit den Pfeiltasten auswählen"),
        items,
    );
}

fn language_picker(wb: &mut Workbench) {
    let cur = wb
        .active_text()
        .map(|(_, d)| d.doc.lang.clone())
        .unwrap_or_default();
    let mut langs: Vec<&crate::lang::Language> = crate::lang::LANGUAGES.iter().collect();
    langs.sort_by_key(|l| l.name.to_lowercase());
    let items = langs
        .into_iter()
        .map(|l| Item {
            label: l.name.to_owned(),
            description: format!("({})", l.id),
            cmd: format!("lang.set|{}", l.id),
            checked: l.id == cur,
            ..Item::default()
        })
        .collect();
    quick::pick(wb, tr("Sprachmodus auswählen"), "", items);
}

fn encoding_picker(wb: &mut Workbench, reopen: bool) {
    if !reopen {
        let items = vec![
            Item {
                label: tr("Mit Codierung erneut öffnen").to_owned(),
                cmd: "encoding.reopen".into(),
                ..Item::default()
            },
            Item {
                label: tr("Mit Codierung speichern").to_owned(),
                cmd: "encoding.savePick".into(),
                ..Item::default()
            },
        ];
        quick::pick(wb, tr("Aktion auswählen"), "", items);
        return;
    }
    encoding_list(wb, "encoding.reopenWith");
}

fn encoding_list(wb: &mut Workbench, cmd: &str) {
    let labels = [
        "UTF-8",
        "UTF-8 BOM",
        "UTF-16LE",
        "UTF-16BE",
        "windows-1252",
        "ISO-8859-1",
        "ISO-8859-15",
        "ISO-8859-2",
        "windows-1250",
        "windows-1251",
        "KOI8-R",
        "Shift_JIS",
        "EUC-JP",
        "GBK",
        "gb18030",
        "Big5",
        "EUC-KR",
        "macintosh",
    ];
    let cur = wb
        .active_text()
        .map(|(_, d)| d.doc.encoding.name().to_owned())
        .unwrap_or_default();
    let items = labels
        .iter()
        .map(|l| Item {
            label: (*l).to_owned(),
            cmd: format!("{cmd}|{l}"),
            checked: l.eq_ignore_ascii_case(&cur),
            ..Item::default()
        })
        .collect();
    quick::pick(wb, tr("Codierung auswählen"), "", items);
}

fn indentation_picker(wb: &mut Workbench) {
    let items = vec![
        Item {
            label: tr("Mit Leerzeichen einrücken").to_owned(),
            cmd: "indent.spaces".into(),
            ..Item::default()
        },
        Item {
            label: tr("Mit Tabulatoren einrücken").to_owned(),
            cmd: "indent.tabs".into(),
            ..Item::default()
        },
        Item {
            label: tr("Einrückung aus Inhalt erkennen").to_owned(),
            cmd: "editor.action.detectIndentation".into(),
            ..Item::default()
        },
        Item {
            label: tr("Einrückung in Leerzeichen umwandeln").to_owned(),
            cmd: "editor.action.indentationToSpaces".into(),
            ..Item::default()
        },
        Item {
            label: tr("Einrückung in Tabulatoren umwandeln").to_owned(),
            cmd: "editor.action.indentationToTabs".into(),
            ..Item::default()
        },
    ];
    quick::pick(wb, tr("Aktion auswählen"), "", items);
}

fn tab_size_picker(wb: &mut Workbench) {
    let cur = wb.active_text().map(|(_, d)| d.doc.tab_size).unwrap_or(4);
    let items = (1..=8)
        .map(|n| Item {
            label: n.to_string(),
            cmd: format!("tabsize.set|{n}"),
            checked: n == cur,
            ..Item::default()
        })
        .collect();
    quick::pick(wb, tr("Tabulatorgröße auswählen"), "", items);
}

fn recent_picker(wb: &mut Workbench) {
    let mut items = Vec::new();
    for (i, f) in wb.state.recent_folders.iter().enumerate() {
        items.push(Item {
            label: f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            description: f.display().to_string(),
            icon: Some(("folder", wb.colors.folder)),
            cmd: format!("recent.open|{}", f.display()),
            separator: (i == 0).then(|| tr("Ordner").to_owned()),
            ..Item::default()
        });
    }
    for (i, f) in wb.state.recent_files.iter().enumerate() {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        items.push(Item {
            icon: Some(crate::icons::file_icon(&name)),
            label: name,
            description: f
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            cmd: format!("recent.open|{}", f.display()),
            separator: (i == 0).then(|| tr("Dateien").to_owned()),
            ..Item::default()
        });
    }
    quick::pick(
        wb,
        tr("Zuletzt geöffnet"),
        tr("Zum Öffnen auswählen"),
        items,
    );
}

fn view_picker(wb: &mut Workbench) {
    let v = |l: &str, c: &str| Item {
        label: l.to_owned(),
        cmd: c.to_owned(),
        ..Item::default()
    };
    let items = vec![
        v(tr("Explorer"), "workbench.view.explorer"),
        v(tr("Suche"), "workbench.view.search"),
        v(tr("Quellcodeverwaltung"), "workbench.view.scm"),
        v(tr("Ausführen und Debuggen"), "workbench.view.debug"),
        v(tr("Gliederung"), "outline.focus"),
        v(tr("Zeitachse"), "timeline.focus"),
        v(tr("Probleme"), "workbench.actions.view.problems"),
        v(tr("Ausgabe"), "workbench.action.output.toggleOutput"),
        v(tr("Debugkonsole"), "workbench.debug.action.toggleRepl"),
        v(tr("Terminal"), "workbench.action.terminal.toggleTerminal"),
        v(tr("Zwei-Ordner-Ansicht"), "moritzedit.dualPane.toggle"),
    ];
    quick::pick(wb, tr("Ansicht öffnen"), "", items);
}

fn editors_picker(wb: &mut Workbench, mru: bool) {
    let mut items = Vec::new();
    for (gi, g) in wb.groups.iter().enumerate() {
        let order: Vec<usize> = if mru {
            let mut o: Vec<usize> = g
                .mru
                .iter()
                .filter_map(|id| g.tabs.iter().position(|t| t.id == *id))
                .collect();
            for i in 0..g.tabs.len() {
                if !o.contains(&i) {
                    o.push(i);
                }
            }
            o
        } else {
            (0..g.tabs.len()).collect()
        };
        for (k, ti) in order.into_iter().enumerate() {
            let t = &g.tabs[ti];
            let title = crate::wb::tabs::title_of(wb, t);
            items.push(Item {
                icon: Some(crate::icons::file_icon(&title)),
                label: title,
                description: if wb.groups.len() > 1 {
                    tr!("Gruppe {n}", n = gi + 1)
                } else {
                    String::new()
                },
                cmd: format!("editors.activate|{gi}:{ti}"),
                separator: (k == 0 && wb.groups.len() > 1).then(|| tr!("Gruppe {n}", n = gi + 1)),
                ..Item::default()
            });
        }
    }
    quick::pick(wb, "", tr("Editor nach Name suchen"), items);
    if mru {
        if let Some(q) = wb.quick.as_mut() {
            q.selected = 1.min(q.items.len().saturating_sub(1));
        }
    }
}

/// mzed's Ctrl+K: cuts the selection, or the current line; lines cut one
/// after another without other changes collect in the clipboard.
fn cut_line(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let has_sel = wb
        .active_text()
        .is_some_and(|(v, _)| v.sels.iter().any(|s| !s.is_empty()));
    if has_sel {
        if let Some((v, _)) = wb.active_text() {
            v.select_mode = false;
        }
        wb.cut_collect = None;
        run(wb, cx, "editor.action.clipboardCutAction", None);
        return;
    }
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let doc_id = v.doc;
    let line = d.doc.char_to_line(v.primary_sel().head);
    let mut text = d.doc.line(line);
    if line + 1 < d.doc.len_lines() || !text.is_empty() {
        text.push('\n');
    }
    let collect = wb.cut_collect.as_ref().is_some_and(|(id, version, _)| {
        *id == doc_id && Some(*version) == wb.docs.get(&doc_id).map(|e| e.doc.version)
    });
    let clip = match (&wb.cut_collect, collect) {
        (Some((_, _, before)), true) => format!("{before}{text}"),
        _ => text,
    };
    with_edit(wb, cx, edit::delete_lines);
    cx.set_clipboard(clip.clone());
    let version = wb.docs.get(&doc_id).map_or(-1, |e| e.doc.version);
    wb.cut_collect = Some((doc_id, version, clip));
}
