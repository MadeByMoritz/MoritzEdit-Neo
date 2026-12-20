// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Opening, saving and closing files; folders, the simple file dialog,
//! explorer file operations, editor groups and the session.

use std::path::{Path, PathBuf};
use std::time::Instant;

use orbit_i18n::tr;
use orbit_kit::geom::Point;
use orbit_kit::Cx;

use crate::services::fsops;
use crate::services::Msg;
use crate::syntax::Highlight;
use crate::text::buffer::Sel;
use crate::text::Document;
use crate::wb::editor::TextView;
use crate::wb::explorer::{EditKind, InlineEdit};
use crate::wb::field::LineInput;
use crate::wb::quick::{self, Item};
use crate::wb::{lsp_ui, overlay, Content, DocEntry, Focus, Group, Tab, View, Workbench};

/// "path:line:col" into a path and a position.
pub fn split_position(s: &str) -> (PathBuf, Option<(usize, usize)>) {
    let parts: Vec<&str> = s.rsplitn(3, ':').collect();
    if parts.len() == 3 {
        if let (Ok(c), Ok(l)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>()) {
            return (
                PathBuf::from(parts[2]),
                Some((l.saturating_sub(1), c.saturating_sub(1))),
            );
        }
    }
    if parts.len() >= 2 {
        if let Ok(l) = parts[0].parse::<usize>() {
            let rest = s.rsplit_once(':').map(|(a, _)| a).unwrap_or(s);
            return (PathBuf::from(rest), Some((l.saturating_sub(1), 0)));
        }
    }
    (PathBuf::from(s), None)
}

fn new_entry(wb: &Workbench, doc: Document) -> DocEntry {
    let lang = crate::lang::by_id(&doc.lang).unwrap_or_else(crate::lang::plaintext);
    let ext = doc
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .map(|e| e.to_string_lossy().into_owned());
    let hl = Highlight::new(lang, ext.as_deref(), wb.syn_theme.clone());
    let v = doc.version;
    let guess = (doc.lang == "plaintext"
        && wb.settings.str("files.defaultLanguage").is_empty()
        && !doc.path.as_ref().is_some_and(|p| {
            // A .txt file stays text.
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))
        }))
    .then_some(-1);
    DocEntry {
        doc,
        hl,
        diags: Vec::new(),
        git: Vec::new(),
        git_version: -1,
        git_base: None,
        saved_version: v,
        autosave_at: None,
        guess,
    }
}

/// Language of a file, honouring `files.associations`.
fn language_for(wb: &Workbench, path: &Path, first_line: &str) -> String {
    if let serde_json::Value::Object(m) = wb.settings.get("files.associations") {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (pat, lang) in m {
            let matches = globset::Glob::new(&pat)
                .map(|g| g.compile_matcher())
                .is_ok_and(|g| g.is_match(&name) || g.is_match(path));
            if matches {
                if let Some(l) = lang.as_str() {
                    return l.to_owned();
                }
            }
        }
    }
    crate::lang::detect(Some(path), first_line).id.to_owned()
}

fn add_tab(wb: &mut Workbench, content: Content, preview: bool) {
    let id = wb.next_tab;
    wb.next_tab += 1;
    let pos = wb.settings.str("workbench.editor.openPositioning");
    let g = wb.group_mut();
    // A preview tab is replaced by the next preview.
    if preview {
        if let Some(i) = g.tabs.iter().position(|t| t.preview) {
            g.tabs[i] = Tab {
                id,
                content,
                preview,
                pinned: false,
            };
            g.active = i;
            g.touch();
            return;
        }
    }
    let at = match pos.as_str() {
        "left" => g.active,
        "first" => g.tabs.iter().take_while(|t| t.pinned).count(),
        "last" => g.tabs.len(),
        _ => (g.active + 1).min(g.tabs.len()),
    };
    let at = if g.tabs.is_empty() { 0 } else { at };
    g.tabs.insert(
        at,
        Tab {
            id,
            content,
            preview,
            pinned: false,
        },
    );
    g.active = at;
    g.touch();
    // Editor limit.
    if wb.settings.bool("workbench.editor.limit.enabled") {
        let limit = wb.settings.num("workbench.editor.limit.value").max(1.0) as usize;
        let g = wb.group_mut();
        while g.tabs.len() > limit {
            let victim = g.mru.last().copied();
            let Some(vid) = victim else { break };
            if let Some(i) = g.tabs.iter().position(|t| t.id == vid && !t.pinned) {
                g.tabs.remove(i);
                g.mru.pop();
                g.active = g.active.min(g.tabs.len() - 1);
            } else {
                break;
            }
        }
    }
}

/// Open a file in the active group (or show it where it is open).
pub fn open_path(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    path: &Path,
    preview: bool,
    pos: Option<(usize, usize)>,
) {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if path.is_dir() {
        open_folder(wb, cx, path);
        return;
    }
    // Images open in the image viewer.
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico"
    ) {
        crate::wb::pages::open_image(wb, cx, &path);
        return;
    }
    // Remember where we were for Go Back.
    if let Some((v, d)) = wb.active_text() {
        if let Some(p) = d.doc.path.clone() {
            let h = v.primary_sel().head;
            wb.nav_back.push((p, h));
            wb.nav_fwd.clear();
        }
    }
    // Already open in this group?
    let found = wb.group().tabs.iter().position(|t| match &t.content {
        Content::Text(v) => wb.docs.get(&v.doc).and_then(|d| d.doc.path.as_ref()) == Some(&path),
        _ => false,
    });
    if let Some(i) = found {
        let g = wb.group_mut();
        g.active = i;
        if !preview {
            g.tabs[i].preview = false;
        }
        g.touch();
    } else {
        let doc_id = wb
            .docs
            .iter()
            .find(|(_, d)| d.doc.path.as_ref() == Some(&path))
            .map(|(id, _)| *id);
        let doc_id = match doc_id {
            Some(id) => id,
            None => {
                let mut doc = match Document::load(&path) {
                    Ok(d) => d,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        let mut d = Document::empty(0);
                        d.path = Some(path.clone());
                        d
                    }
                    Err(e) => {
                        wb.error(tr!(
                            "„{p}“ kann nicht geöffnet werden: {e}",
                            p = path.display(),
                            e = e
                        ));
                        return;
                    }
                };
                // Binary files are refused like VS Code does.
                if doc.len_chars() > 0 && doc.rope.chars().take(8000).any(|c| c == '\0') {
                    wb.error(tr!(
                        "„{p}“ ist eine Binärdatei und wird nicht im Editor angezeigt.",
                        p = path.display()
                    ));
                    return;
                }
                if !wb.settings.bool("editor.detectIndentation") {
                    doc.tab_size = wb.settings.num("editor.tabSize").max(1.0) as usize;
                    doc.insert_spaces = wb.settings.bool("editor.insertSpaces");
                } else if crate::text::buffer::detect_indent(&doc.rope).0.is_none() {
                    doc.tab_size = wb.settings.num("editor.tabSize").max(1.0) as usize;
                    doc.insert_spaces = wb.settings.bool("editor.insertSpaces");
                }
                doc.lang = language_for(wb, &path, &doc.line(0));
                let lang_tab = wb
                    .settings
                    .get_for("editor.tabSize", Some(&doc.lang.clone()));
                if wb.settings.user.contains_key(&format!("[{}]", doc.lang)) {
                    if let Some(n) = lang_tab.as_u64() {
                        doc.tab_size = n as usize;
                    }
                }
                let id = wb.next_doc;
                wb.next_doc += 1;
                let entry = new_entry(wb, doc);
                wb.docs.insert(id, entry);
                wb.state.add_recent_file(&path);
                lsp_ui::did_open(wb, id);
                crate::wb::scm::request_base(wb, id);
                id
            }
        };
        add_tab(wb, Content::Text(TextView::new(doc_id)), preview);
    }
    if let Some((l, c)) = pos {
        if let Some((v, d)) = wb.active_text() {
            let p = d.doc.lc_to_pos(l, c);
            v.set_sels(vec![Sel::caret(p)], &d.doc);
            v.reveal_center = true;
        }
    }
    if wb.settings.bool("explorer.autoReveal") && wb.view == View::Explorer {
        wb.explorer.reveal(&path);
        crate::wb::sidebar::ensure_visible(wb);
    }
    wb.update_title();
    cx.request_paint();
}

pub fn new_untitled(wb: &mut Workbench, cx: &mut Cx<'_>, content: Option<(&str, String)>) {
    wb.untitled += 1;
    let mut doc = Document::empty(wb.untitled);
    doc.tab_size = wb.settings.num("editor.tabSize").max(1.0) as usize;
    doc.insert_spaces = wb.settings.bool("editor.insertSpaces");
    let def = wb.settings.str("files.defaultLanguage");
    if !def.is_empty() {
        doc.lang = def;
    }
    if let Some((lang, text)) = content {
        doc.set_loaded(&text);
        doc.lang = lang.to_owned();
    }
    let id = wb.next_doc;
    wb.next_doc += 1;
    let entry = new_entry(wb, doc);
    wb.docs.insert(id, entry);
    add_tab(wb, Content::Text(TextView::new(id)), false);
    wb.focus = Focus::Editor;
    wb.update_title();
    cx.request_paint();
}

pub fn create_file(wb: &mut Workbench, cx: &mut Cx<'_>, p: &Path) {
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !p.exists() {
        if let Err(e) = std::fs::write(p, "") {
            wb.error(tr!("Datei konnte nicht erstellt werden: {e}", e = e));
            return;
        }
    }
    wb.explorer.invalidate(&[p.to_path_buf()]);
    open_path(wb, cx, p, false, None);
    wb.focus = Focus::Editor;
}

pub fn open_folder(wb: &mut Workbench, cx: &mut Cx<'_>, folder: PathBuf) {
    if wb.folder() == Some(folder.as_path()) {
        return;
    }
    save_session(wb);
    wb.set_folder(Some(folder));
    wb.view = View::Explorer;
    wb.sidebar_visible = true;
    lsp_ui::folder_changed(wb);
    cx.request_paint();
}

pub fn close_folder(wb: &mut Workbench, cx: &mut Cx<'_>) {
    save_session(wb);
    close_many(wb, cx, None, |_, _, _| true);
    wb.set_folder(None);
    wb.state.last_folder = None;
    wb.state.save(&wb.paths);
}

// --- simple file dialog ------------------------------------------------

fn dialog_dir(wb: &Workbench) -> PathBuf {
    wb.active_path()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .or_else(|| wb.folder().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())))
}

pub fn dialog(wb: &mut Workbench, folder: bool) {
    wb.dialog_folder = folder;
    wb.dialog_add = false;
    let d = dialog_dir(wb);
    show_dir(wb, &d);
}

pub fn dialog_add(wb: &mut Workbench) {
    wb.dialog_folder = true;
    wb.dialog_add = true;
    let d = dialog_dir(wb);
    show_dir(wb, &d);
}

fn show_dir(wb: &mut Workbench, dir: &Path) {
    let mut items = Vec::new();
    if wb.dialog_folder {
        items.push(Item {
            label: tr("Diesen Ordner öffnen").to_owned(),
            description: dir.display().to_string(),
            icon: Some(("check", wb.colors.accent)),
            cmd: format!("files.dialog.pick|!{}", dir.display()),
            ..Item::default()
        });
    }
    if let Some(parent) = dir.parent() {
        items.push(Item {
            label: "..".into(),
            icon: Some(("folder", wb.colors.folder)),
            cmd: format!("files.dialog.pick|{}", parent.display()),
            ..Item::default()
        });
    }
    let hidden = false;
    if let Ok(list) = fsops::list_dir(dir, hidden, fsops::Sort::Name) {
        for e in list.into_iter().filter(|e| !e.parent) {
            if wb.dialog_folder && !e.is_dir {
                continue;
            }
            let p = dir.join(&e.name);
            items.push(Item {
                icon: Some(if e.is_dir {
                    ("folder", wb.colors.folder)
                } else {
                    crate::icons::file_icon(&e.name)
                }),
                label: e.name.clone(),
                description: if e.is_dir {
                    String::new()
                } else {
                    fsops::human_size(e.size)
                },
                cmd: format!("files.dialog.pick|{}", p.display()),
                ..Item::default()
            });
        }
    }
    let title = if wb.dialog_folder {
        tr("Ordner öffnen")
    } else {
        tr("Datei öffnen")
    };
    quick::pick(wb, title, &dir.display().to_string(), items);
    if let Some(q) = wb.quick.as_mut() {
        q.message = dir.display().to_string();
    }
}

pub fn dialog_pick(wb: &mut Workbench, cx: &mut Cx<'_>, s: String) {
    if let Some(dir) = s.strip_prefix('!') {
        let p = PathBuf::from(dir);
        if wb.dialog_add {
            wb.add_folder(p);
        } else {
            open_folder(wb, cx, p);
        }
        return;
    }
    let p = PathBuf::from(&s);
    if p.is_dir() {
        show_dir(wb, &p);
    } else {
        open_path(wb, cx, &p, false, None);
        wb.focus = Focus::Editor;
    }
}

// --- saving -------------------------------------------------------------

fn prepare_save(wb: &mut Workbench, doc_id: u64) {
    let trim = wb.settings.bool("files.trimTrailingWhitespace");
    let final_nl = wb.settings.bool("files.insertFinalNewline");
    let trim_final = wb.settings.bool("files.trimFinalNewlines");
    let Some(d) = wb.docs.get_mut(&doc_id) else {
        return;
    };
    let sels = vec![Sel::caret(0)];
    if trim {
        let e = crate::text::edit::trim_trailing_whitespace(&d.doc, &sels);
        if !e.changes.is_empty() {
            crate::text::edit::commit(&mut d.doc, &sels, e);
        }
    }
    if trim_final {
        let text = d.doc.text();
        let trimmed = text.trim_end_matches('\n').len();
        let keep = trimmed + usize::from(text.len() > trimmed);
        if keep < text.len() {
            let a = text[..keep].chars().count();
            let n = d.doc.len_chars();
            d.doc.apply(
                vec![crate::text::Change::delete(a, n)],
                &sels,
                &sels,
                crate::text::EditKind::Other,
            );
        }
    }
    if final_nl && d.doc.len_chars() > 0 && d.doc.char_at(d.doc.len_chars() - 1) != Some('\n') {
        let n = d.doc.len_chars();
        d.doc.apply(
            vec![crate::text::Change::insert(n, "\n")],
            &sels,
            &sels,
            crate::text::EditKind::Other,
        );
    }
}

/// Save a document; untitled ones ask for a name.
pub fn save_doc(wb: &mut Workbench, cx: &mut Cx<'_>, doc_id: u64, format: bool) -> bool {
    let Some(path) = wb.docs.get(&doc_id).and_then(|d| d.doc.path.clone()) else {
        let name = wb
            .docs
            .get(&doc_id)
            .map(|d| d.doc.name())
            .unwrap_or_default();
        let dir = dialog_dir(wb);
        wb.save_as_doc = Some(doc_id);
        quick::prompt(
            wb,
            tr("Speichern unter"),
            tr("Vollständiger Pfad"),
            &dir.join(format!("{name}.txt")).display().to_string(),
            "files.saveAsPath",
        );
        return false;
    };
    if format && wb.settings.bool("editor.formatOnSave") && lsp_ui::can_format(wb, doc_id) {
        lsp_ui::format(wb, doc_id, false, true);
        return true;
    }
    prepare_save(wb, doc_id);
    write_doc(wb, cx, doc_id, &path)
}

pub fn write_doc(wb: &mut Workbench, cx: &mut Cx<'_>, doc_id: u64, path: &Path) -> bool {
    let Some(d) = wb.docs.get_mut(&doc_id) else {
        return false;
    };
    // Changed on disk since it was loaded?
    if let (Some(known), Ok(now)) = (
        d.doc.disk_mtime,
        std::fs::metadata(path).and_then(|m| m.modified()),
    ) {
        if now > known && d.doc.path.as_deref() == Some(path) && d.doc.conflict {
            overlay::ask(
                wb,
                2,
                tr("Speichern fehlgeschlagen"),
                tr("Die Datei wurde auf dem Datenträger geändert. Mit der eigenen Fassung überschreiben?"),
                vec![
                    (tr("Überschreiben").to_owned(), "file.overwrite".to_owned()),
                    (tr("Neu laden").to_owned(), format!("file.reload|{doc_id}")),
                    (tr("Abbrechen").to_owned(), String::new()),
                ],
            );
            return false;
        }
    }
    let Some(d) = wb.docs.get_mut(&doc_id) else {
        return false;
    };
    match d.doc.save_to(path) {
        Ok(()) => {
            d.saved_version = d.doc.version;
            d.autosave_at = None;
            remove_backup(wb, doc_id);
            lsp_ui::did_save(wb, doc_id);
            wb.refresh_git();
            crate::wb::scm::request_base(wb, doc_id);
            if path == wb.paths.settings()
                || path == wb.paths.keybindings()
                || wb
                    .folder()
                    .is_some_and(|f| path == f.join(".vscode/settings.json"))
            {
                reload_config(wb);
            }
            wb.update_title();
            cx.request_paint();
            true
        }
        Err(e) => {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                wb.error(tr!("„{p}“ konnte nicht gespeichert werden: keine Schreibrechte. Mit „Speichern unter“ an einem anderen Ort speichern.", p = path.display()));
            } else {
                wb.error(tr!(
                    "„{p}“ konnte nicht gespeichert werden: {e}",
                    p = path.display(),
                    e = e
                ));
            }
            false
        }
    }
}

/// settings.json or keybindings.json changed: read them again.
pub fn reload_config(wb: &mut Workbench) {
    let folder = wb.folder().map(Path::to_path_buf);
    wb.settings = crate::settings::Settings::load(&wb.paths, folder.as_deref());
    if let Some(e) = wb.settings.error.clone() {
        wb.error(tr!("settings.json enthält einen Fehler: {e}", e = e));
    }
    let (km, err) = crate::commands::Keymap::load(
        &wb.paths.keybindings(),
        &wb.settings.str("moritzedit.keymap"),
    );
    wb.keymap = km;
    if let Some(e) = err {
        wb.error(tr!("keybindings.json enthält einen Fehler: {e}", e = e));
    }
    wb.apply_settings();
    wb.menus_flag = true;
}

pub fn save_active(wb: &mut Workbench, cx: &mut Cx<'_>, save_as: bool, format: bool) {
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    if save_as {
        let cur = wb
            .docs
            .get(&id)
            .and_then(|d| d.doc.path.clone())
            .unwrap_or_else(|| {
                dialog_dir(wb).join(wb.docs.get(&id).map(|d| d.doc.name()).unwrap_or_default())
            });
        wb.save_as_doc = Some(id);
        quick::prompt(
            wb,
            tr("Speichern unter"),
            tr("Vollständiger Pfad"),
            &cur.display().to_string(),
            "files.saveAsPath",
        );
        return;
    }
    save_doc(wb, cx, id, format);
}

pub fn save_as_path(wb: &mut Workbench, cx: &mut Cx<'_>, s: String) {
    let Some(id) = wb.save_as_doc.take() else {
        return;
    };
    if s.trim().is_empty() {
        return;
    }
    let p = PathBuf::from(s.trim());
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let was_untitled = wb.docs.get(&id).is_some_and(|d| d.doc.path.is_none());
    if write_doc(wb, cx, id, &p) {
        let lang = language_for(
            wb,
            &p,
            &wb.docs.get(&id).map(|d| d.doc.line(0)).unwrap_or_default(),
        );
        if was_untitled || wb.docs.get(&id).is_some_and(|d| d.doc.lang == "plaintext") {
            set_language_of(wb, id, &lang);
        }
        wb.state.add_recent_file(&p);
        wb.explorer.invalidate(&[p.clone()]);
        lsp_ui::did_open(wb, id);
    }
}

pub fn save_all(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let ids: Vec<u64> = wb
        .docs
        .iter()
        .filter(|(_, d)| d.doc.is_dirty() && d.doc.path.is_some())
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        save_doc(wb, cx, id, true);
    }
}

pub fn save_all_quiet(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let ids: Vec<u64> = wb
        .docs
        .iter()
        .filter(|(_, d)| d.doc.is_dirty() && d.doc.path.is_some() && !d.doc.readonly)
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        save_doc(wb, cx, id, false);
    }
}

pub fn revert_active(wb: &mut Workbench, cx: &mut Cx<'_>) {
    if let Some(id) = wb.active_doc_id() {
        reload_doc(wb, id);
        cx.request_paint();
    }
}

fn reload_doc(wb: &mut Workbench, id: u64) {
    let Some(d) = wb.docs.get_mut(&id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    if let Ok(bytes) = std::fs::read(&p) {
        let (text, enc, bom) = crate::text::buffer::decode(&bytes);
        let n = d.doc.len_chars();
        let s = vec![Sel::caret(0)];
        d.doc.apply(
            vec![crate::text::Change::new(0, n, text)],
            &s,
            &s,
            crate::text::EditKind::Other,
        );
        d.doc.encoding = enc;
        d.doc.bom = bom;
        d.doc.mark_saved();
        d.doc.conflict = false;
        d.doc.disk_mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
    }
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            if let Content::Text(v) = &mut t.content {
                if v.doc == id {
                    if let Some(d) = wb.docs.get(&id) {
                        v.clamp(&d.doc);
                    }
                }
            }
        }
    }
    lsp_ui::did_change(wb, id);
}

pub fn reload_from_disk(wb: &mut Workbench, cx: &mut Cx<'_>, a: Option<String>) {
    let id = a
        .and_then(|s| s.parse().ok())
        .or_else(|| wb.active_doc_id());
    if let Some(id) = id {
        reload_doc(wb, id);
    }
    cx.request_paint();
}

pub fn reopen_with(wb: &mut Workbench, cx: &mut Cx<'_>, enc: &'static encoding_rs::Encoding) {
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    let Some(d) = wb.docs.get_mut(&id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    if let Ok(bytes) = std::fs::read(&p) {
        let text = crate::text::buffer::decode_with(&bytes, enc);
        d.doc.set_loaded(&text);
        d.doc.encoding = enc;
        d.hl.invalidate(0);
    }
    cx.request_paint();
}

pub fn set_language(wb: &mut Workbench, lang: &str) {
    if let Some(id) = wb.active_doc_id() {
        set_language_of(wb, id, lang);
        // Picked by hand: no more guessing.
        if let Some(d) = wb.docs.get_mut(&id) {
            d.guess = None;
        }
    }
}

/// Gives documents without a known type the language their text looks
/// like; runs with the workbench's timer.
pub fn guess_languages(wb: &mut Workbench) {
    if !wb.settings.bool("workbench.editor.languageDetection") {
        return;
    }
    let todo: Vec<(u64, String)> = wb
        .docs
        .iter()
        .filter(|(_, d)| d.guess.is_some_and(|v| v != d.doc.version))
        .map(|(id, d)| (*id, d.doc.slice(0, d.doc.len_chars().min(20_000))))
        .collect();
    for (id, text) in todo {
        let found = crate::guess::guess(&text);
        let Some(d) = wb.docs.get_mut(&id) else {
            continue;
        };
        d.guess = Some(d.doc.version);
        // Unclear text keeps what it had, so the colours do not flicker
        // while a line is half typed.
        if let Some(lang) = found.filter(|l| *l != d.doc.lang) {
            set_language_of(wb, id, lang);
        }
    }
}

fn set_language_of(wb: &mut Workbench, id: u64, lang: &str) {
    lsp_ui::did_close(wb, id);
    let theme = wb.syn_theme.clone();
    if let Some(d) = wb.docs.get_mut(&id) {
        d.doc.lang = lang.to_owned();
        let l = crate::lang::by_id(lang).unwrap_or_else(crate::lang::plaintext);
        let ext = d
            .doc
            .path
            .as_ref()
            .and_then(|p| p.extension())
            .map(|e| e.to_string_lossy().into_owned());
        d.hl = Highlight::new(l, ext.as_deref(), theme);
        d.diags.clear();
    }
    lsp_ui::did_open(wb, id);
}

// --- autosave, backups and the session ----------------------------------

pub fn autosave_tick(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let now = Instant::now();
    let due: Vec<u64> = wb
        .docs
        .iter()
        .filter(|(_, d)| {
            d.autosave_at.is_some_and(|t| t <= now) && d.doc.is_dirty() && d.doc.path.is_some()
        })
        .map(|(id, _)| *id)
        .collect();
    for id in due {
        save_doc(wb, cx, id, false);
    }
    // Hot exit: keep backups of dirty documents.
    if wb.settings.str("files.hotExit") != "off" && wb.started.elapsed().as_secs() % 5 == 0 {
        write_backups(wb);
    }
}

fn backup_name(d: &Document) -> String {
    match &d.path {
        Some(p) => format!("file-{:016x}", hash(&p.to_string_lossy())),
        None => format!("untitled-{}", d.untitled),
    }
}

fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn write_backups(wb: &mut Workbench) {
    let dir = wb.paths.backups();
    for d in wb.docs.values() {
        if !d.doc.is_dirty() {
            continue;
        }
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let meta = serde_json::json!({
            "path": d.doc.path.as_ref().map(|p| p.display().to_string()),
            "lang": d.doc.lang,
            "untitled": d.doc.untitled,
        });
        let body = format!("{}\n{}", meta, d.doc.text());
        let _ = crate::text::buffer::write_atomic(&dir.join(backup_name(&d.doc)), body.as_bytes());
    }
}

fn remove_backup(wb: &Workbench, id: u64) {
    if let Some(d) = wb.docs.get(&id) {
        let _ = std::fs::remove_file(wb.paths.backups().join(backup_name(&d.doc)));
    }
}

/// Restore dirty documents from the last run.
fn restore_backups(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let dir = wb.paths.backups();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        let _ = std::fs::remove_file(e.path());
        let Some((meta, body)) = text.split_once('\n') else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<serde_json::Value>(meta) else {
            continue;
        };
        if let Some(p) = meta.get("path").and_then(|p| p.as_str()) {
            let p = PathBuf::from(p);
            open_path(wb, cx, &p, false, None);
            if let Some((v, d)) = wb.active_text() {
                d.doc.replace_all(body, &v.sels);
                v.clamp(&d.doc);
            }
        } else {
            let lang = meta
                .get("lang")
                .and_then(|l| l.as_str())
                .unwrap_or("plaintext")
                .to_owned();
            new_untitled(wb, cx, Some((&lang, String::new())));
            if let Some((v, d)) = wb.active_text() {
                d.doc.replace_all(body, &v.sels);
            }
        }
    }
}

pub fn save_session(wb: &mut Workbench) {
    let mut files = Vec::new();
    for g in &wb.groups {
        for t in &g.tabs {
            if let Content::Text(v) = &t.content {
                if let Some(p) = wb.docs.get(&v.doc).and_then(|d| d.doc.path.clone()) {
                    files.push(p);
                }
            }
        }
    }
    wb.state.open_files = files;
    wb.state.sidebar_width = Some(wb.sidebar_width);
    wb.state.panel_height = Some(wb.panel.height);
    wb.state.panel_visible = wb.panel.visible;
    if let Some(f) = wb.folder() {
        wb.state.last_folder = Some(f.to_path_buf());
    }
    if wb.settings.str("files.hotExit") != "off" {
        write_backups(wb);
    }
    wb.state.save(&wb.paths);
}

/// First things after the window opened.
pub fn startup(wb: &mut Workbench, cx: &mut Cx<'_>, restore: bool) {
    if restore && wb.settings.str("window.restoreWindows") != "none" {
        let files = wb.state.open_files.clone();
        for f in files.iter().filter(|f| f.is_file()) {
            if wb.folder().is_none_or(|d| f.starts_with(d)) {
                open_path(wb, cx, f, false, None);
            }
        }
    }
    restore_backups(wb, cx);
    let has_tabs = wb.groups.iter().any(|g| !g.tabs.is_empty());
    if !has_tabs {
        match wb.settings.str("workbench.startupEditor").as_str() {
            "welcomePage" => crate::wb::pages::open_welcome(wb, cx),
            "newUntitledFile" => new_untitled(wb, cx, None),
            "readme" => {
                let readme = wb
                    .folder()
                    .map(|f| f.join("README.md"))
                    .filter(|p| p.is_file());
                match readme {
                    Some(r) => {
                        open_path(wb, cx, &r, false, None);
                        crate::wb::pages::open_markdown(wb, cx, false);
                    }
                    None => crate::wb::pages::open_welcome(wb, cx),
                }
            }
            _ => {}
        }
    }
    if wb.panel.visible && wb.panel.terminals.is_empty() {
        wb.panel.tab = crate::wb::panel::PanelTab::Terminal;
        crate::wb::panel::new_terminal(wb, None, None, None, &[]);
        wb.focus = Focus::Editor;
    }
    if let Some(e) = wb.settings.error.clone() {
        wb.error(tr!("settings.json enthält einen Fehler: {e}", e = e));
    }
}

/// The window should close: true when it may.
pub fn request_quit(wb: &mut Workbench, cx: &mut Cx<'_>) -> bool {
    let hot = wb.settings.str("files.hotExit") != "off";
    let dirty: Vec<String> = wb
        .docs
        .values()
        .filter(|d| d.doc.is_dirty())
        .map(|d| d.doc.name())
        .collect();
    if hot || dirty.is_empty() {
        save_session(wb);
        wb.lsp.shutdown_all();
        lsp_ui::stop_debug(wb);
        return true;
    }
    let _ = cx;
    overlay::ask(
        wb,
        2,
        tr("Änderungen speichern?"),
        &tr!(
            "Folgende Dateien haben ungespeicherte Änderungen:\n{list}",
            list = dirty.join("\n")
        ),
        vec![
            (tr("Alle speichern").to_owned(), "quit.saveAll".to_owned()),
            (tr("Nicht speichern").to_owned(), "quit.now".to_owned()),
            (tr("Abbrechen").to_owned(), String::new()),
        ],
    );
    false
}

// --- closing ----------------------------------------------------------------

fn tab_doc(t: &Tab) -> Option<u64> {
    match &t.content {
        Content::Text(v) => Some(v.doc),
        _ => None,
    }
}

/// Close a tab; asks when it holds the last view of a dirty document.
pub fn close_tab(wb: &mut Workbench, cx: &mut Cx<'_>, gi: usize, ti: usize, force: bool) {
    let Some(tab) = wb.groups.get(gi).and_then(|g| g.tabs.get(ti)) else {
        return;
    };
    let doc = tab_doc(tab);
    if let Some(id) = doc {
        let views = wb
            .groups
            .iter()
            .flat_map(|g| g.tabs.iter())
            .filter(|t| tab_doc(t) == Some(id))
            .count();
        let dirty = wb.docs.get(&id).is_some_and(|d| d.doc.is_dirty());
        if dirty && views == 1 && !force {
            let name = wb.docs.get(&id).map(|d| d.doc.name()).unwrap_or_default();
            overlay::ask(
                wb,
                2,
                &tr!(
                    "Sollen die Änderungen an „{n}“ gespeichert werden?",
                    n = name
                ),
                tr("Ohne Speichern gehen die Änderungen verloren."),
                vec![
                    (
                        tr("Speichern").to_owned(),
                        format!("save.then.close|{gi}:{ti}"),
                    ),
                    (
                        tr("Nicht speichern").to_owned(),
                        format!("save.dont|{gi}:{ti}"),
                    ),
                    (tr("Abbrechen").to_owned(), String::new()),
                ],
            );
            return;
        }
    }
    let tab = wb.groups[gi].tabs.remove(ti);
    if let Content::Dual(d) = &tab.content {
        wb.state.dual_left = Some(d.panes[0].dir.clone());
        wb.state.dual_right = Some(d.panes[1].dir.clone());
    }
    let g = &mut wb.groups[gi];
    g.mru.retain(|x| *x != tab.id);
    // The most recently used tab becomes active.
    let next = g
        .mru
        .first()
        .and_then(|id| g.tabs.iter().position(|t| t.id == *id));
    g.active = next.unwrap_or(ti.min(g.tabs.len().saturating_sub(1)));
    if let Some(id) = doc {
        let still = wb.groups.iter().flat_map(|g| g.tabs.iter()).any(|t| {
            tab_doc(t) == Some(id) || matches!(&t.content, Content::Markdown(m) if m.doc == id)
        });
        if !still {
            if let Some(p) = wb.docs.get(&id).and_then(|d| d.doc.path.clone()) {
                wb.closed.push(p);
            }
            remove_backup(wb, id);
            lsp_ui::did_close(wb, id);
            wb.docs.remove(&id);
        }
    }
    drop_empty_groups(wb);
    wb.update_title();
    cx.request_paint();
}

pub fn drop_empty_groups(wb: &mut Workbench) {
    if wb.groups.len() > 1 {
        let before = wb.groups.len();
        wb.groups.retain(|g| !g.tabs.is_empty());
        if wb.groups.is_empty() {
            wb.groups.push(Group::default());
        }
        if wb.groups.len() != before {
            wb.group_sizes = vec![1.0 / wb.groups.len() as f32; wb.groups.len()];
        }
        wb.active_group = wb.active_group.min(wb.groups.len() - 1);
    }
}

pub fn close_without_saving(wb: &mut Workbench, cx: &mut Cx<'_>, a: Option<String>) {
    if let Some((g, t)) = a.and_then(|s| {
        let (g, t) = s.split_once(':')?;
        Some((g.parse().ok()?, t.parse().ok()?))
    }) {
        close_tab(wb, cx, g, t, true);
    }
}

pub fn save_then_close(wb: &mut Workbench, cx: &mut Cx<'_>, a: Option<String>) {
    let Some((g, t)) = a.and_then(|s| {
        let (g, t) = s.split_once(':')?;
        Some((g.parse::<usize>().ok()?, t.parse::<usize>().ok()?))
    }) else {
        return;
    };
    let doc = wb
        .groups
        .get(g)
        .and_then(|gr| gr.tabs.get(t))
        .and_then(tab_doc);
    if let Some(id) = doc {
        if save_doc(wb, cx, id, true) {
            close_tab(wb, cx, g, t, true);
        }
    }
}

/// Close tabs matching `f(group, index, dirty)`; dirty ones ask once.
pub fn close_many(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    group: Option<usize>,
    f: impl Fn(usize, usize, bool) -> bool,
) {
    let mut targets: Vec<(usize, usize)> = Vec::new();
    let mut dirty_names = Vec::new();
    for (gi, g) in wb.groups.iter().enumerate() {
        if group.is_some_and(|x| x != gi) {
            continue;
        }
        for (ti, t) in g.tabs.iter().enumerate() {
            let dirty = tab_doc(t)
                .and_then(|id| wb.docs.get(&id))
                .is_some_and(|d| d.doc.is_dirty());
            if t.pinned && group.is_some() {
                continue;
            }
            if f(gi, ti, dirty) {
                if dirty {
                    dirty_names.push(crate::wb::tabs::title_of(wb, t));
                } else {
                    targets.push((gi, ti));
                }
            }
        }
    }
    for (gi, ti) in targets.into_iter().rev() {
        close_tab(wb, cx, gi, ti, true);
    }
    if !dirty_names.is_empty() {
        wb.info(tr!(
            "Nicht geschlossen, weil ungespeichert: {list}",
            list = dirty_names.join(", ")
        ));
    }
}

// --- groups --------------------------------------------------------------------

pub fn split(wb: &mut Workbench, cx: &mut Cx<'_>, horizontal: bool) {
    if wb.groups.len() == 1 {
        wb.groups_horizontal = horizontal;
    }
    let content = match wb.group().active_tab().map(|t| &t.content) {
        Some(Content::Text(v)) => {
            let mut nv = TextView::new(v.doc);
            nv.sels = v.sels.clone();
            nv.scroll_y = v.scroll_y;
            Some(Content::Text(nv))
        }
        _ => None,
    };
    let at = wb.active_group + 1;
    wb.groups.insert(at, Group::default());
    wb.group_sizes = vec![1.0 / wb.groups.len() as f32; wb.groups.len()];
    wb.active_group = at;
    if let Some(c) = content {
        add_tab(wb, c, false);
    }
    wb.focus = Focus::Editor;
    cx.request_paint();
}

pub fn join_groups(wb: &mut Workbench) {
    let mut all = Vec::new();
    for g in wb.groups.drain(..) {
        all.extend(g.tabs);
    }
    let mut g = Group::default();
    g.tabs = all;
    wb.groups = vec![g];
    wb.group_sizes = vec![1.0];
    wb.active_group = 0;
}

pub fn move_to_group(wb: &mut Workbench, next: bool) {
    let gi = wb.active_group;
    let target = if next {
        if gi + 1 >= wb.groups.len() {
            wb.groups.push(Group::default());
            wb.group_sizes = vec![1.0 / wb.groups.len() as f32; wb.groups.len()];
        }
        gi + 1
    } else if gi == 0 {
        return;
    } else {
        gi - 1
    };
    let g = &mut wb.groups[gi];
    if g.tabs.is_empty() {
        return;
    }
    let t = g.tabs.remove(g.active);
    g.active = g.active.min(g.tabs.len().saturating_sub(1));
    let tg = &mut wb.groups[target];
    tg.tabs.push(t);
    tg.active = tg.tabs.len() - 1;
    tg.touch();
    wb.active_group = target;
    drop_empty_groups(wb);
}

pub fn navigate(wb: &mut Workbench, cx: &mut Cx<'_>, back: bool) {
    let entry = if back {
        wb.nav_back.pop()
    } else {
        wb.nav_fwd.pop()
    };
    let Some((p, pos)) = entry else {
        return;
    };
    if let Some((v, d)) = wb.active_text() {
        if let Some(cur) = d.doc.path.clone() {
            let h = v.primary_sel().head;
            if back {
                wb.nav_fwd.push((cur, h));
            } else {
                wb.nav_back.push((cur, h));
            }
        }
    }
    let saved = std::mem::take(&mut wb.nav_back);
    open_path(wb, cx, &p, false, None);
    wb.nav_back = saved;
    if let Some((v, d)) = wb.active_text() {
        v.set_sels(vec![Sel::caret(pos.min(d.doc.len_chars()))], &d.doc);
        v.reveal_center = true;
    }
}

// --- config files ---------------------------------------------------------

fn ensure_file(p: &Path, default: &str) {
    if !p.exists() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, default);
    }
}

pub fn open_settings_json(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let p = wb.paths.settings();
    ensure_file(&p, "{\n}\n");
    open_path(wb, cx, &p, false, None);
}

pub fn open_keybindings_json(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let p = wb.paths.keybindings();
    ensure_file(
        &p,
        &format!(
            "// {}\n[\n]\n",
            tr("Eigene Tastenkombinationen; sie gehen den Standards vor.")
        ),
    );
    open_path(wb, cx, &p, false, None);
}

pub fn open_snippets(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let lang = wb
        .active_text()
        .map(|(_, d)| d.doc.lang.clone())
        .unwrap_or_else(|| "global".into());
    let name = if lang == "global" {
        "global.code-snippets".to_owned()
    } else {
        format!("{lang}.json")
    };
    let p = wb.paths.snippets().join(name);
    ensure_file(
        &p,
        &format!(
            "{{\n  // {}\n  // \"Print\": {{\n  //   \"prefix\": \"log\",\n  //   \"body\": [\"print($1)\", \"$0\"],\n  //   \"description\": \"…\"\n  // }}\n}}\n",
            tr("Snippets: Name, Präfix, Inhalt mit $1, $2 und $0.")
        ),
    );
    open_path(wb, cx, &p, false, None);
}

// --- explorer operations ----------------------------------------------------

pub fn begin_new(wb: &mut Workbench, folder: bool) {
    wb.view = View::Explorer;
    wb.sidebar_visible = true;
    wb.focus = Focus::Sidebar;
    let Some(dir) = wb.explorer.target_dir() else {
        wb.info(tr("Zuerst einen Ordner öffnen."));
        return;
    };
    wb.explorer.expanded.insert(dir.clone());
    wb.explorer.rebuild();
    wb.explorer.edit = Some(InlineEdit {
        kind: if folder {
            EditKind::NewFolder
        } else {
            EditKind::NewFile
        },
        path: dir,
        input: LineInput::default(),
    });
}

pub fn begin_rename(wb: &mut Workbench) {
    let Some(row) = wb.explorer.focused().cloned() else {
        return;
    };
    let name = row
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut input = LineInput::new(&name);
    // Select the name without its extension.
    input.anchor = 0;
    input.caret = if row.is_dir {
        name.len()
    } else {
        name.rfind('.').filter(|i| *i > 0).unwrap_or(name.len())
    };
    wb.focus = Focus::Sidebar;
    wb.explorer.edit = Some(InlineEdit {
        kind: EditKind::Rename,
        path: row.path,
        input,
    });
}

pub fn finish_inline(wb: &mut Workbench, cx: &mut Cx<'_>, commit: bool) {
    let Some(e) = wb.explorer.edit.take() else {
        return;
    };
    let name = e.input.text.trim().to_owned();
    if !commit || name.is_empty() {
        return;
    }
    match e.kind {
        EditKind::NewFile | EditKind::NewFolder => {
            // "a/b/c.txt" creates the folders too.
            let p = e.path.join(&name);
            let res = if e.kind == EditKind::NewFolder {
                std::fs::create_dir_all(&p)
            } else {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&p)
                    .map(|_| ())
            };
            match res {
                Ok(()) => {
                    wb.explorer.invalidate(&[p.clone()]);
                    wb.explorer.reveal(&p);
                    if e.kind == EditKind::NewFile {
                        open_path(wb, cx, &p, false, None);
                        wb.focus = Focus::Editor;
                    }
                }
                Err(err) => wb.error(tr!(
                    "„{n}“ konnte nicht erstellt werden: {e}",
                    n = name,
                    e = err
                )),
            }
        }
        EditKind::Rename => {
            if !fsops::valid_name(&name) {
                wb.error(tr!("„{n}“ ist kein gültiger Name.", n = name));
                return;
            }
            let Some(parent) = e.path.parent() else {
                return;
            };
            let to = parent.join(&name);
            if to == e.path {
                return;
            }
            if to.exists()
                && !to
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&e.path.to_string_lossy())
            {
                wb.error(tr!("„{n}“ gibt es hier schon.", n = name));
                return;
            }
            match std::fs::rename(&e.path, &to) {
                Ok(()) => {
                    path_renamed(wb, &e.path, &to);
                    wb.explorer.invalidate(&[e.path.clone(), to.clone()]);
                    wb.explorer.reveal(&to);
                    wb.refresh_git();
                }
                Err(err) => wb.error(tr!("Umbenennen fehlgeschlagen: {e}", e = err)),
            }
        }
    }
}

/// Open documents follow a renamed file or folder.
pub fn path_renamed(wb: &mut Workbench, from: &Path, to: &Path) {
    let ids: Vec<u64> = wb.docs.keys().copied().collect();
    for id in ids {
        let Some(p) = wb.docs.get(&id).and_then(|d| d.doc.path.clone()) else {
            continue;
        };
        if let Ok(rest) = p.strip_prefix(from) {
            let np = if rest.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(rest)
            };
            lsp_ui::did_close(wb, id);
            if let Some(d) = wb.docs.get_mut(&id) {
                d.doc.path = Some(np);
            }
            lsp_ui::did_open(wb, id);
        }
    }
}

pub fn delete_selected(wb: &mut Workbench, cx: &mut Cx<'_>, confirmed: bool) {
    let items = wb.explorer.selection();
    if items.is_empty() {
        return;
    }
    let trash = wb.settings.bool("files.enableTrash");
    if !confirmed && wb.settings.bool("explorer.confirmDelete") {
        let what = if items.len() == 1 {
            tr!(
                "„{n}“",
                n = items[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        } else {
            tr!("{n} Elemente", n = items.len())
        };
        let text = if trash {
            tr!("Soll {w} in den Papierkorb verschoben werden?", w = what)
        } else {
            tr!("Soll {w} endgültig gelöscht werden?", w = what)
        };
        overlay::ask(
            wb,
            2,
            &text,
            if trash {
                tr("Aus dem Papierkorb lässt es sich wiederherstellen.")
            } else {
                tr("Das lässt sich nicht rückgängig machen.")
            },
            vec![
                (
                    if trash {
                        tr("In den Papierkorb")
                    } else {
                        tr("Löschen")
                    }
                    .to_owned(),
                    "explorer.deleteConfirmed".to_owned(),
                ),
                (tr("Abbrechen").to_owned(), String::new()),
            ],
        );
        return;
    }
    let _ = cx;
    if let Some(b) = wb.bridge.clone() {
        std::thread::spawn(move || {
            let mut errors = Vec::new();
            let mut ok = 0;
            for p in &items {
                let r = if trash {
                    fsops::trash(p).map_err(|e| e.to_string())
                } else {
                    let mut rep = fsops::Report::default();
                    fsops::delete_tree(p, &mut rep);
                    if rep.errors.is_empty() {
                        Ok(())
                    } else {
                        Err(rep.errors.join("; "))
                    }
                };
                match r {
                    Ok(()) => ok += 1,
                    Err(e) => errors.push(e),
                }
            }
            b.tx.send(Msg::FileOp {
                ok,
                errors,
                refresh: items,
            });
        });
    }
    wb.explorer.selected.clear();
}

pub fn delete_permanently(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let old = wb.settings.bool("files.enableTrash");
    wb.settings
        .user
        .insert("files.enableTrash".into(), serde_json::Value::Bool(false));
    delete_selected(wb, cx, false);
    wb.settings
        .user
        .insert("files.enableTrash".into(), serde_json::Value::Bool(old));
}

pub fn paste_files(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some((items, cut)) = wb.explorer.clipboard.clone() else {
        // Files copied in other programs arrive as a URI list.
        if let Some(list) = cx.clipboard_files() {
            let items: Vec<PathBuf> = list
                .lines()
                .filter_map(crate::services::lsp::path_of)
                .collect();
            if let Some(dir) = wb.explorer.target_dir() {
                transfer(wb, items, dir, false);
            }
        }
        return;
    };
    let Some(dir) = wb.explorer.target_dir() else {
        return;
    };
    if cut {
        wb.explorer.clipboard = None;
    }
    transfer(wb, items, dir, cut);
}

pub fn move_into(wb: &mut Workbench, _cx: &mut Cx<'_>, items: Vec<PathBuf>, dir: PathBuf) {
    transfer(wb, items, dir, true);
}

/// Copy or move files in the background.
pub fn transfer(wb: &mut Workbench, items: Vec<PathBuf>, dir: PathBuf, mv: bool) {
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    std::thread::spawn(move || {
        let mut rep = fsops::Report::default();
        let mut refresh = vec![dir.clone()];
        for p in &items {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if mv {
                let to = dir.join(&name);
                if to == *p {
                    continue;
                }
                fsops::move_tree(p, &to, fsops::Conflict::Skip, &mut rep);
            } else {
                // Copying onto itself makes "name Kopie 1".
                let to = fsops::free_name(&dir, &name);
                fsops::copy_tree(p, &to, fsops::Conflict::Skip, &mut rep);
            }
            refresh.push(p.clone());
        }
        b.tx.send(Msg::FileOp {
            ok: rep.done,
            errors: rep.errors,
            refresh,
        });
    });
}

pub fn on_file_op(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    _ok: usize,
    errors: Vec<String>,
    refresh: Vec<PathBuf>,
) {
    wb.explorer.invalidate(&refresh);
    crate::wb::dual::refresh_all(wb);
    if !errors.is_empty() {
        wb.error(errors.join("\n"));
    }
    // Close editors of deleted files when asked to.
    if wb.settings.bool("workbench.editor.closeOnFileDelete") {
        let gone: Vec<(usize, usize)> = wb
            .groups
            .iter()
            .enumerate()
            .flat_map(|(gi, g)| g.tabs.iter().enumerate().map(move |(ti, t)| (gi, ti, t)))
            .filter_map(|(gi, ti, t)| {
                let id = tab_doc(t)?;
                let p = wb.docs.get(&id)?.doc.path.clone()?;
                (!p.exists()).then_some((gi, ti))
            })
            .collect();
        for (gi, ti) in gone.into_iter().rev() {
            close_tab(wb, cx, gi, ti, true);
        }
    }
    wb.refresh_git();
}

pub fn on_fs_changed(wb: &mut Workbench, cx: &mut Cx<'_>, paths: Vec<PathBuf>) {
    let git_changed = paths
        .iter()
        .any(|p| p.components().any(|c| c.as_os_str() == ".git"));
    let real: Vec<PathBuf> = paths
        .into_iter()
        .filter(|p| !p.components().any(|c| c.as_os_str() == ".git"))
        .collect();
    if !real.is_empty() {
        wb.explorer.invalidate(&real);
        crate::wb::dual::refresh_all(wb);
    }
    // Open documents changed on disk.
    let ids: Vec<u64> = wb.docs.keys().copied().collect();
    for id in ids {
        let Some(d) = wb.docs.get_mut(&id) else {
            continue;
        };
        let Some(p) = d.doc.path.clone() else {
            continue;
        };
        if !real.contains(&p) {
            continue;
        }
        let now = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
        if now.is_none() || now == d.doc.disk_mtime {
            continue;
        }
        if d.doc.is_dirty() {
            d.doc.conflict = true;
            let name = d.doc.name();
            wb.notes.push(crate::wb::Note {
                kind: 2,
                text: tr!("„{n}“ wurde auf dem Datenträger geändert.", n = name),
                at: Instant::now(),
                actions: vec![
                    (tr("Neu laden").to_owned(), format!("file.reload|{id}")),
                    (tr("Behalten").to_owned(), "file.keepMine".to_owned()),
                ],
                sticky: true,
            });
        } else {
            reload_doc(wb, id);
        }
    }
    if git_changed || !real.is_empty() {
        wb.refresh_git();
    }
    cx.request_paint();
}

/// Files dropped from another program.
pub fn drop_payload(wb: &mut Workbench, cx: &mut Cx<'_>, data: &str, _pos: Point) {
    for line in data.lines() {
        let p = crate::services::lsp::path_of(line.trim())
            .unwrap_or_else(|| PathBuf::from(line.trim()));
        if p.is_dir() {
            open_folder(wb, cx, p);
        } else if p.is_file() {
            open_path(wb, cx, &p, false, None);
        }
    }
}

pub fn spawn_window(folder: Option<PathBuf>) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mzneo"));
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--new-window");
    if let Some(f) = folder {
        cmd.arg(f);
    }
    let _ = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// An external terminal in a folder: Komet on PinkStarOS, else the usual
/// suspects.
pub fn external_terminal(dir: Option<PathBuf>) {
    for prog in [
        "komet",
        "x-terminal-emulator",
        "foot",
        "gnome-terminal",
        "konsole",
        "xterm",
    ] {
        let mut cmd = std::process::Command::new(prog);
        if let Some(d) = &dir {
            cmd.current_dir(d);
        }
        if cmd
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
        {
            return;
        }
    }
}

impl Workbench {
    /// Problems of files that are not open, for explorer decorations.
    pub fn lsp_ui_problems(&self, path: &Path, is_dir: bool) -> usize {
        self.panel
            .problems
            .iter()
            .filter(|(p, _)| {
                if is_dir {
                    p.starts_with(path)
                } else {
                    p.as_path() == path
                }
            })
            .filter(|(p, _)| !self.docs.values().any(|d| d.doc.path.as_ref() == Some(*p)))
            .map(|(_, ds)| ds.iter().filter(|d| d.severity == 1).count())
            .sum()
    }

    pub fn menus_dirty(&mut self) -> bool {
        std::mem::take(&mut self.menus_flag)
    }

    /// The terminal keeps Komet's colours; the editor theme does not
    /// change them.
    pub fn update_terminal_colors(&mut self) {}
}
