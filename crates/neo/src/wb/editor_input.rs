// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Input of the text editor: keys, mouse, scrolling, the find widget,
//! completion and snippets.

use std::time::{Duration, Instant};

use orbit_kit::event::{KeyEvent, Keysym, Modifiers, MouseButton};
use orbit_kit::geom::Point;
use orbit_kit::Cx;

use crate::text::buffer::{map_sels, Change, Sel};
use crate::text::edit::{self, Edit};
use crate::text::find::{self, FindOptions};
use crate::text::EditKind;
use crate::wb::editor::{Completion, CompletionItem, Drag, SnippetSession, TextView};
use crate::wb::field::Outcome;
use crate::wb::paint_editor::find_layout;
use crate::wb::{lsp_ui, Content, Focus, Workbench};

/// Apply an edit to the active editor: commit, follow other views on the
/// same document, tell language servers, reveal the caret.
pub fn apply(wb: &mut Workbench, cx: &mut Cx<'_>, e: Edit) {
    if e.changes.is_empty() {
        if let Some((v, d)) = wb.active_text() {
            v.set_sels(e.sels, &d.doc);
        }
        return;
    }
    let surround = wb.settings.num("editor.cursorSurroundingLines") as usize;
    let gi = wb.active_group;
    let Some((view, entry)) = wb.active_text() else {
        return;
    };
    if entry.doc.readonly {
        return;
    }
    let doc_id = view.doc;
    let before = view.sels.clone();
    let mut changes = e.changes.clone();
    changes.sort_by_key(|c| c.start);
    let sels = edit::commit(&mut entry.doc, &before, e);
    view.sels = sels;
    view.primary = view.sels.len().saturating_sub(1).min(view.primary.max(0));
    view.reveal(&entry.doc, surround);
    // Snippet tab stops follow the edit.
    if let Some(sn) = view.snippet.as_mut() {
        for stop in &mut sn.stops {
            for r in stop.iter_mut() {
                r.0 = crate::text::buffer::map_pos(&changes, r.0, false);
                r.1 = crate::text::buffer::map_pos(&changes, r.1, true);
            }
        }
    }
    let path = entry.doc.path.clone();
    let head = view.primary_sel().head;
    if let Some(p) = path {
        wb.last_edit = Some((p, head));
    }
    // Other editors on this document keep their places.
    let active_tab = wb.groups[gi].active;
    for (g, group) in wb.groups.iter_mut().enumerate() {
        for (t, tab) in group.tabs.iter_mut().enumerate() {
            if g == gi && t == active_tab {
                continue;
            }
            if let Content::Text(v) = &mut tab.content {
                if v.doc == doc_id {
                    v.sels = map_sels(&changes, &v.sels);
                }
            }
        }
    }
    after_change(wb, cx, doc_id);
}

/// Bookkeeping after any change of a document.
pub fn after_change(wb: &mut Workbench, cx: &mut Cx<'_>, doc_id: u64) {
    if let Some(d) = wb.docs.get_mut(&doc_id) {
        let delay = wb.settings.num("files.autoSaveDelay").max(100.0) as u64;
        if wb.settings.str("files.autoSave") == "afterDelay" {
            d.autosave_at = Some(Instant::now() + Duration::from_millis(delay));
        }
        // A tab that is edited is no longer a preview.
    }
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            if let Content::Text(v) = &t.content {
                if v.doc == doc_id {
                    t.preview = false;
                }
            }
        }
    }
    lsp_ui::did_change(wb, doc_id);
    crate::wb::scm::update_marks(wb, doc_id);
    wb.update_title();
    cx.request_paint();
}

/// Text typed through the input method.
pub fn type_text(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    if wb.focus != Focus::Editor {
        return;
    }
    if let Some(q) = wb.quick.as_mut() {
        q.input.insert(text);
        crate::wb::quick::refresh(wb);
        return;
    }
    let auto_close = wb.settings.str("editor.autoClosingBrackets") != "never";
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let e = edit::type_text(&d.doc, &v.sels, text, auto_close);
    apply(wb, cx, e);
    after_typing(wb, cx, text);
}

/// Completion and signature help after typed text.
fn after_typing(wb: &mut Workbench, cx: &mut Cx<'_>, text: &str) {
    let quick = wb.settings.bool("editor.quickSuggestions");
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    v.last_typed = Some(Instant::now());
    let doc_id = v.doc;
    let last = text.chars().last().unwrap_or(' ');
    let (start, word) = v.word_before(&d.doc);
    let lang = d.doc.lang.clone();
    if v.completion.is_some() {
        if word.is_empty() && !last.is_alphanumeric() && last != '_' {
            v.completion = None;
        } else {
            filter_completion(v, &word);
        }
    }
    let triggers = lsp_ui::trigger_chars(wb, &lang);
    let is_trigger = triggers.iter().any(|t| t.ends_with(last));
    if is_trigger || (quick && word.chars().count() >= 1 && (last.is_alphanumeric() || last == '_'))
    {
        let needs = wb
            .active_text()
            .map(|(v, _)| {
                v.completion
                    .as_ref()
                    .is_none_or(|c| c.word_start != start || is_trigger)
            })
            .unwrap_or(false);
        if needs {
            lsp_ui::request_completion(wb, cx, doc_id, is_trigger.then_some(last));
        }
    }
    let sig = lsp_ui::sig_trigger_chars(wb, &lang);
    if sig.iter().any(|t| t.ends_with(last)) || last == '(' || last == ',' {
        lsp_ui::request_signature(wb, doc_id);
    } else if last == ')' {
        if let Some((v, _)) = wb.active_text() {
            v.signature = None;
        }
    }
}

/// Narrow the completion list to the typed word.
pub fn filter_completion(v: &mut TextView, word: &str) {
    let Some(c) = v.completion.as_mut() else {
        return;
    };
    let mut scored: Vec<(i64, usize)> = c
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let key = if it.filter.is_empty() {
                &it.label
            } else {
                &it.filter
            };
            crate::wb::editor::fuzzy(word, key).map(|(s, _)| (s, i))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| c.items[a.1].sort.cmp(&c.items[b.1].sort))
    });
    c.shown = scored.into_iter().map(|(_, i)| i).collect();
    c.selected = 0;
    c.scroll = 0;
    if c.shown.is_empty() {
        v.completion = None;
    }
}

/// Insert the chosen completion item.
pub fn accept_completion(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some((v, _)) = wb.active_text() else {
        return;
    };
    let Some(comp) = v.completion.take() else {
        return;
    };
    let Some(item) = comp
        .shown
        .get(comp.selected)
        .and_then(|i| comp.items.get(*i))
        .cloned()
    else {
        return;
    };
    let head = v.primary_sel().head;
    let from = item.replace_from.unwrap_or(comp.word_start).min(head);
    insert_item(wb, cx, &item, from);
}

fn insert_item(wb: &mut Workbench, cx: &mut Cx<'_>, item: &CompletionItem, from: usize) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let head = v.primary_sel().head;
    let delta = head - from;
    if item.snippet {
        insert_snippet(wb, cx, &item.insert, delta);
        return;
    }
    // Every caret replaces the same number of chars before it.
    let changes: Vec<Change> = v
        .sels
        .iter()
        .map(|s| Change::new(s.head.saturating_sub(delta), s.head, item.insert.clone()))
        .collect();
    let n = item.insert.chars().count();
    let mut sorted = changes.clone();
    sorted.sort_by_key(|c| c.start);
    let after: Vec<Sel> = sorted
        .iter()
        .map(|c| Sel::caret(crate::text::buffer::map_pos(&sorted, c.start, false) + n))
        .collect();
    let _ = d;
    apply(
        wb,
        cx,
        Edit {
            changes: sorted,
            sels: after,
            kind: EditKind::Other,
        },
    );
}

/// Insert a snippet body at every caret, replacing `delta` chars before.
pub fn insert_snippet(wb: &mut Workbench, cx: &mut Cx<'_>, body: &str, delta: usize) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let line = d.doc.char_to_line(v.primary_sel().head);
    let indent = d.doc.indent_of(line);
    let unit = d.doc.indent_unit();
    let body = body
        .replace('\t', &unit)
        .replace('\n', &format!("\n{indent}"));
    let (text, stops) = crate::wb::editor::parse_snippet(&body);
    let mut sels: Vec<Sel> = v.sels.clone();
    sels.sort_by_key(|s| s.start());
    let n = text.chars().count();
    let mut changes = Vec::new();
    let mut all_stops: Vec<Vec<(usize, usize)>> = vec![Vec::new(); stops.len()];
    let mut shift: isize = 0;
    for s in &sels {
        let start = s
            .start()
            .saturating_sub(if s.is_empty() { delta } else { 0 });
        changes.push(Change::new(start, s.end(), text.clone()));
        let base = (start as isize + shift) as usize;
        for (i, st) in stops.iter().enumerate() {
            for (a, b) in st {
                all_stops[i].push((base + a, base + b));
            }
        }
        shift += n as isize - (s.end() - start) as isize;
    }
    let first = all_stops.first().cloned().unwrap_or_default();
    let new_sels: Vec<Sel> = first.iter().map(|(a, b)| Sel::new(*a, *b)).collect();
    let _ = d;
    apply(
        wb,
        cx,
        Edit {
            changes,
            sels: new_sels,
            kind: EditKind::Other,
        },
    );
    if let Some((v, _)) = wb.active_text() {
        v.snippet = (all_stops.len() > 1).then_some(SnippetSession {
            stops: all_stops,
            current: 0,
        });
    }
}

fn snippet_jump(wb: &mut Workbench, forward: bool) -> bool {
    let Some((v, d)) = wb.active_text() else {
        return false;
    };
    let Some(sn) = v.snippet.as_mut() else {
        return false;
    };
    let next = if forward {
        sn.current + 1
    } else {
        match sn.current.checked_sub(1) {
            Some(n) => n,
            None => return true,
        }
    };
    if next >= sn.stops.len() {
        v.snippet = None;
        return false;
    }
    sn.current = next;
    let sels: Vec<Sel> = sn.stops[next]
        .iter()
        .map(|(a, b)| Sel::new(*a, *b))
        .collect();
    let last = next + 1 == sn.stops.len();
    v.set_sels(sels, &d.doc);
    if last {
        v.snippet = None;
    }
    true
}

// --- find widget ---------------------------------------------------------

/// Recompute matches of the find widget.
pub fn update_find(v: &mut TextView, doc: &crate::text::Document) {
    let f = &mut v.find;
    let key = (
        doc.version,
        f.query.text.clone(),
        f.opts.case_sensitive,
        f.opts.whole_word,
        f.opts.regex,
    );
    if f.key == key && f.scope.is_none() {
        return;
    }
    f.key = key;
    f.error = false;
    f.matches.clear();
    if f.query.text.is_empty() {
        f.current = None;
        return;
    }
    match find::build(&f.query.text, &f.opts) {
        Ok(re) => {
            let mut all = find::find_all(doc, &re, 100_000);
            if let Some((a, b)) = f.scope {
                all.retain(|(s, e)| *s >= a && *e <= b);
            }
            f.matches = all;
        }
        Err(_) => f.error = true,
    }
    let head = v.sels.get(v.primary).map_or(0, |s| s.start());
    let f = &mut v.find;
    f.current = f
        .matches
        .iter()
        .position(|(a, _)| *a >= head)
        .or((!f.matches.is_empty()).then_some(0));
}

pub fn open_find(wb: &mut Workbench, replace: bool) {
    let seed = wb.settings.str("editor.find.seedSearchStringFromSelection");
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let p = v.primary_sel();
    let text = if !p.is_empty() {
        let s = d.doc.slice(p.start(), p.end());
        (!s.contains('\n')).then_some(s)
    } else if seed == "always" {
        edit::word_at(&d.doc, p.head).map(|(a, b)| d.doc.slice(a, b))
    } else {
        None
    };
    if let Some(t) = text.filter(|_| seed != "never") {
        v.find.query.set(&t);
    }
    v.find.query.select_all();
    v.find.visible = true;
    v.find.focused = true;
    v.find.focus_replace = false;
    v.find.replace = replace || (v.find.replace && v.find.visible);
    if replace {
        v.find.replace = true;
    }
    v.find.key.0 = -1;
    update_find(v, &d.doc);
}

/// Go to the next or previous match.
pub fn find_step(wb: &mut Workbench, forward: bool) {
    let surround = wb.settings.num("editor.cursorSurroundingLines") as usize;
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    if v.find.query.text.is_empty() {
        // F3 without a query searches for the word at the caret.
        let p = v.primary_sel();
        if let Some((a, b)) = edit::word_at(&d.doc, p.head) {
            v.find.query.set(&d.doc.slice(a, b));
        }
    }
    update_find(v, &d.doc);
    let n = v.find.matches.len();
    if n == 0 {
        return;
    }
    let head = v.primary_sel();
    let i = if forward {
        v.find
            .matches
            .iter()
            .position(|(a, _)| *a >= head.end())
            .unwrap_or(0)
    } else {
        v.find
            .matches
            .iter()
            .rposition(|(_, b)| *b <= head.start())
            .unwrap_or(n - 1)
    };
    v.find.current = Some(i);
    let (a, b) = v.find.matches[i];
    v.set_sels(vec![Sel::new(a, b)], &d.doc);
    v.reveal_center = false;
    v.reveal(&d.doc, surround.max(3));
}

fn replace_one(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    update_find(v, &d.doc);
    let Some(i) = v.find.current else {
        return find_step(wb, true);
    };
    let Some((a, b)) = v.find.matches.get(i).copied() else {
        return;
    };
    let Ok(re) = find::build(&v.find.query.text, &v.find.opts) else {
        return;
    };
    let matched = d.doc.slice(a, b);
    let with = find::replacement(&re, &matched, &v.find.replace_with.text, &v.find.opts);
    let n = with.chars().count();
    apply(
        wb,
        cx,
        Edit {
            changes: vec![Change::new(a, b, with)],
            sels: vec![Sel::caret(a + n)],
            kind: EditKind::Other,
        },
    );
    find_step(wb, true);
}

fn replace_all(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    v.find.key.0 = -1;
    update_find(v, &d.doc);
    let Ok(re) = find::build(&v.find.query.text, &v.find.opts) else {
        return;
    };
    let opts: FindOptions = v.find.opts.clone();
    let with = v.find.replace_with.text.clone();
    let changes: Vec<Change> = v
        .find
        .matches
        .iter()
        .map(|(a, b)| {
            let m = d.doc.slice(*a, *b);
            Change::new(*a, *b, find::replacement(&re, &m, &with, &opts))
        })
        .collect();
    let n = changes.len();
    if n == 0 {
        return;
    }
    let sels = v.sels.clone();
    let after = map_sels(&changes, &sels);
    apply(
        wb,
        cx,
        Edit {
            changes,
            sels: after,
            kind: EditKind::Other,
        },
    );
    wb.status_message(orbit_i18n::trn(
        "{n} Vorkommen ersetzt",
        "{n} Vorkommen ersetzt",
        n as u64,
        &[],
    ));
}

/// Keys that go to widgets inside the editor before key bindings.
pub fn pre_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    // Dual pane: letters jump, other keys through bindings.
    if let Some(d) = wb.active_dual() {
        let _ = d;
        return crate::wb::dual::pre_key(wb, cx, k);
    }
    if crate::wb::pages::pre_key(wb, cx, k) {
        return true;
    }
    let m = k.mods;
    if wb.active_text().is_none() {
        return false;
    }
    // Rename box.
    if lsp_ui::rename_active(wb) {
        return lsp_ui::rename_key(wb, cx, k);
    }
    let Some((v, d)) = wb.active_text() else {
        return false;
    };
    let _ = d;
    // Completion list.
    if v.completion.is_some() {
        let accept_enter = wb.settings.str("editor.acceptSuggestionOnEnter") != "off";
        let Some((v, _)) = wb.active_text() else {
            return false;
        };
        let Some(c) = v.completion.as_mut() else {
            return false;
        };
        let n = c.shown.len();
        match k.keysym {
            Keysym::UP if !m.alt => {
                c.selected = if c.selected == 0 {
                    n - 1
                } else {
                    c.selected - 1
                };
                return true;
            }
            Keysym::DOWN if !m.alt => {
                c.selected = (c.selected + 1) % n.max(1);
                return true;
            }
            Keysym::PAGE_UP => {
                c.selected = c.selected.saturating_sub(10);
                return true;
            }
            Keysym::PAGE_DOWN => {
                c.selected = (c.selected + 10).min(n - 1);
                return true;
            }
            Keysym::ESCAPE => {
                v.completion = None;
                return true;
            }
            Keysym::TAB => {
                accept_completion(wb, cx);
                return true;
            }
            s if s.is_enter() && accept_enter && !m.shift && !m.ctrl => {
                accept_completion(wb, cx);
                return true;
            }
            _ => {}
        }
        if m.ctrl && k.keysym == Keysym::SPACE {
            c.details = !c.details;
            return true;
        }
    }
    let Some((v, _)) = wb.active_text() else {
        return false;
    };
    // Snippet placeholders.
    if v.snippet.is_some() && v.completion.is_none() {
        match k.keysym {
            Keysym::TAB if !m.shift => {
                if snippet_jump(wb, true) {
                    return true;
                }
            }
            Keysym::ISO_LEFT_TAB | Keysym::TAB if m.shift || k.keysym == Keysym::ISO_LEFT_TAB => {
                if snippet_jump(wb, false) {
                    return true;
                }
            }
            Keysym::ESCAPE => {
                v.snippet = None;
                return true;
            }
            _ => {}
        }
    }
    let Some((v, d)) = wb.active_text() else {
        return false;
    };
    // Find widget with the keyboard.
    if v.find.visible && v.find.focused {
        if k.keysym == Keysym::ESCAPE {
            v.find.visible = false;
            v.find.focused = false;
            return true;
        }
        if k.keysym.is_enter() {
            if v.find.focus_replace {
                if m.ctrl && m.alt {
                    replace_all(wb, cx);
                } else {
                    replace_one(wb, cx);
                }
            } else {
                find_step(wb, !m.shift);
            }
            return true;
        }
        if (k.keysym == Keysym::TAB || k.keysym == Keysym::ISO_LEFT_TAB) && !m.ctrl {
            if v.find.replace {
                v.find.focus_replace = !v.find.focus_replace;
            }
            return true;
        }
        if m.alt && !m.ctrl {
            match k.keysym.letter() {
                Some('c') => v.find.opts.case_sensitive = !v.find.opts.case_sensitive,
                Some('w') => v.find.opts.whole_word = !v.find.opts.whole_word,
                Some('r') => v.find.opts.regex = !v.find.opts.regex,
                Some('p') => v.find.opts.preserve_case = !v.find.opts.preserve_case,
                Some('l') => {
                    let s = v.primary_sel();
                    v.find.scope = if v.find.scope.is_some() || s.is_empty() {
                        None
                    } else {
                        Some((s.start(), s.end()))
                    };
                }
                _ => return false,
            }
            v.find.key.0 = -1;
            update_find(v, &d.doc);
            return true;
        }
        // Editing keys of the field; bindings like Ctrl+F still work.
        let field = if v.find.focus_replace {
            &mut v.find.replace_with
        } else {
            &mut v.find.query
        };
        let ctrl_letter = m.ctrl
            && matches!(
                k.keysym.letter(),
                Some('f' | 'h' | 'g' | 'p' | 'w' | 's' | 'n' | 'o' | 'b' | 'j' | 'q' | 'k')
            );
        if ctrl_letter {
            return false;
        }
        match field.key(cx, k) {
            Outcome::Changed => {
                update_find(v, &d.doc);
                // Searching moves to the first match after the caret.
                if !v.find.focus_replace {
                    if let Some(i) = v.find.current {
                        let (a, b) = v.find.matches[i];
                        let doc = &d.doc;
                        v.sels = vec![Sel::new(a, b)];
                        v.reveal(doc, 3);
                    }
                }
                return true;
            }
            Outcome::Moved => return true,
            Outcome::Ignored => return false,
            _ => return true,
        }
    }
    false
}

/// Keys of the text editor that are not bindings.
pub fn key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    if wb.active_dual().is_some() {
        return crate::wb::dual::key(wb, cx, k);
    }
    if crate::wb::pages::key(wb, cx, k) {
        return true;
    }
    if k.keysym.is_enter() {
        // The new line indents by the language, so it must be known now
        // and not only at the next timer round.
        crate::wb::files::guess_languages(wb);
    }
    // mzed's selection mode: arrow keys extend, Esc ends, typing ends it.
    let mut sticky = k.clone();
    if let Some((v, d)) = wb.active_text() {
        if v.select_mode {
            let nav = matches!(
                k.keysym,
                Keysym::UP
                    | Keysym::DOWN
                    | Keysym::LEFT
                    | Keysym::RIGHT
                    | Keysym::HOME
                    | Keysym::END
                    | Keysym::PAGE_UP
                    | Keysym::PAGE_DOWN
            );
            if k.keysym == Keysym::ESCAPE {
                v.select_mode = false;
                let head = v.primary_sel().head;
                v.set_sels(vec![Sel::caret(head)], &d.doc);
                return true;
            } else if nav {
                sticky.mods.shift = true;
            } else if !k.mods.ctrl && !k.mods.alt {
                v.select_mode = false;
            }
        }
    }
    let k = &sticky;
    let lang = match wb.active_text() {
        Some((_, d)) => d.doc.lang.clone(),
        None => return false,
    };
    let opts = wb.opts(&lang);
    let surround = opts.cursor_surround;
    if k.keysym == Keysym::ESCAPE {
        let Some((v, d)) = wb.active_text() else {
            return false;
        };
        if v.hover.is_some() || v.signature.is_some() {
            v.hover = None;
            v.signature = None;
        } else if v.find.visible {
            v.find.visible = false;
        } else if v.sels.len() > 1 {
            let p = v.primary_sel();
            v.set_sels(vec![p], &d.doc);
        } else {
            let p = v.primary_sel();
            v.set_sels(vec![Sel::caret(p.head)], &d.doc);
        }
        return true;
    }
    let Some((v, d)) = wb.active_text() else {
        return false;
    };
    if v.find.visible && v.find.focused {
        v.find.focused = false;
    }
    if d.doc.readonly && k.text.as_ref().is_some_and(|t| !t.is_empty()) && !k.mods.ctrl {
        wb.status_message(orbit_i18n::tr("Die Datei ist schreibgeschützt.").to_owned());
        return true;
    }
    let (taken, e) = v.nav_key(&d.doc, k, &opts);
    if !taken {
        return false;
    }
    let typed = k.text.clone().filter(|t| {
        !t.is_empty() && !k.mods.ctrl && !k.mods.alt && t.chars().all(|c| !c.is_control())
    });
    match e {
        Some(e) => {
            let was_typing = e.kind == EditKind::Typing;
            if e.kind != EditKind::Typing {
                if let Some((v, _)) = wb.active_text() {
                    v.completion = None;
                }
            }
            apply(wb, cx, e);
            if was_typing {
                if let Some(t) = typed {
                    after_typing(wb, cx, &t);
                }
            } else if k.keysym == Keysym::BACKSPACE {
                if let Some((v, d)) = wb.active_text() {
                    let (_, word) = v.word_before(&d.doc);
                    if v.completion.is_some() {
                        filter_completion(v, &word);
                    }
                }
            }
        }
        None => {
            if let Some((v, d)) = wb.active_text() {
                v.completion = None;
                v.hover = None;
                d.doc.seal_undo();
                v.reveal(&d.doc, surround);
            }
            push_nav(wb);
        }
    }
    cx.request_paint();
    true
}

/// Remember big jumps for Go Back.
fn push_nav(_wb: &mut Workbench) {}

// --- mouse ---------------------------------------------------------------

fn view_at(wb: &mut Workbench, gi: usize) -> Option<(&mut TextView, &mut crate::wb::DocEntry)> {
    let Workbench { groups, docs, .. } = wb;
    let g = groups.get_mut(gi)?;
    let tab = g.tabs.get_mut(g.active)?;
    match &mut tab.content {
        Content::Text(v) => {
            let d = docs.get_mut(&v.doc)?;
            Some((v, d))
        }
        _ => None,
    }
}

pub fn press(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    gi: usize,
    pos: Point,
    button: MouseButton,
    clicks: u32,
    mods: Modifiers,
) {
    let is_dual = matches!(
        wb.groups[gi].active_tab().map(|t| &t.content),
        Some(Content::Dual(_))
    );
    if is_dual {
        crate::wb::dual::press(wb, cx, pos, button, clicks, mods);
        return;
    }
    let is_text = matches!(
        wb.groups[gi].active_tab().map(|t| &t.content),
        Some(Content::Text(_))
    );
    if !is_text {
        crate::wb::pages::press(wb, cx, gi, pos, button, clicks, mods);
        return;
    }
    let multi_alt = wb.settings.str("editor.multiCursorModifier") != "ctrlCmd";
    let surround = wb.settings.num("editor.cursorSurroundingLines") as usize;
    let Some((v, d)) = view_at(wb, gi) else {
        return;
    };
    v.hover = None;
    let g = v.geo;
    // Completion list click.
    if v.completion.is_some() {
        v.completion = None;
    }
    // Find widget.
    if v.find.visible && g.find.contains(pos) {
        let l = find_layout(v);
        v.find.focused = true;
        if l.toggle.contains(pos) {
            v.find.replace = !v.find.replace;
        } else if l.case.contains(pos) {
            v.find.opts.case_sensitive = !v.find.opts.case_sensitive;
        } else if l.word.contains(pos) {
            v.find.opts.whole_word = !v.find.opts.whole_word;
        } else if l.regex.contains(pos) {
            v.find.opts.regex = !v.find.opts.regex;
        } else if l.close.contains(pos) {
            v.find.visible = false;
            v.find.focused = false;
        } else if l.in_sel.contains(pos) {
            let s = v.primary_sel();
            v.find.scope = if v.find.scope.is_some() || s.is_empty() {
                None
            } else {
                Some((s.start(), s.end()))
            };
        } else if l.prev.contains(pos) {
            find_step(wb, false);
            return;
        } else if l.next.contains(pos) {
            find_step(wb, true);
            return;
        } else if v.find.replace && l.preserve.contains(pos) {
            v.find.opts.preserve_case = !v.find.opts.preserve_case;
        } else if v.find.replace && l.replace_one.contains(pos) {
            replace_one(wb, cx);
            return;
        } else if v.find.replace && l.replace_all.contains(pos) {
            replace_all(wb, cx);
            return;
        } else if l.replace.contains(pos) && v.find.replace {
            v.find.focus_replace = true;
        } else if l.input.contains(pos) {
            v.find.focus_replace = false;
        }
        v.find.key.0 = -1;
        update_find(v, &d.doc);
        return;
    }
    if v.find.visible {
        v.find.focused = false;
    }
    // Scroll bar and minimap.
    if g.vscroll.contains(pos) {
        let lh = g.line_h;
        let content = (v.rows.len() as f32 * lh + g.text.h).max(g.text.h);
        let h = (g.vscroll.h * g.text.h / content).max(20.0);
        let y =
            g.vscroll.y + (g.vscroll.h - h) * (v.scroll_y / (content - g.text.h).max(1.0)).min(1.0);
        if pos.y >= y && pos.y <= y + h {
            v.drag = Drag::Scrollbar { grab: pos.y - y };
        } else {
            let frac = ((pos.y - g.vscroll.y) / g.vscroll.h).clamp(0.0, 1.0);
            v.scroll_y = frac * (content - g.text.h);
            v.drag = Drag::Scrollbar { grab: h / 2.0 };
        }
        return;
    }
    if g.minimap.w > 0.0 && g.minimap.contains(pos) {
        v.drag = Drag::Minimap;
        minimap_to(v, pos);
        return;
    }
    if g.wrap_cols == 0 && g.max_width > g.text.w && g.hscroll.contains(pos) {
        let w = (g.hscroll.w * g.hscroll.w / g.max_width).max(20.0);
        let x = g.hscroll.x
            + (g.hscroll.w - w) * (v.scroll_x / (g.max_width - g.hscroll.w).max(1.0)).min(1.0);
        v.drag = Drag::HScrollbar {
            grab: if pos.x >= x && pos.x <= x + w {
                pos.x - x
            } else {
                w / 2.0
            },
        };
        return;
    }
    // Gutter: breakpoints, folding, line selection.
    if g.gutter.contains(pos) {
        let (line, _) = v.xy_to_lc(&d.doc, Point::new(g.text.x, pos.y));
        if g.glyph.contains(pos) {
            let path = d.doc.path.clone();
            if let Some(p) = path {
                lsp_ui::toggle_breakpoint(wb, &p, line);
            }
            return;
        }
        if g.fold.contains(pos) {
            if v.toggle_fold(&d.doc, line) {
                v.update_rows(&d.doc, g.wrap_cols);
            }
            return;
        }
        let a = d.doc.line_start(line);
        let b = if line + 1 < d.doc.len_lines() {
            d.doc.line_start(line + 1)
        } else {
            d.doc.len_chars()
        };
        if mods.shift {
            let anchor = v.primary_sel().anchor;
            v.set_sels(
                vec![Sel::new(anchor, if b > anchor { b } else { a })],
                &d.doc,
            );
        } else {
            v.set_sels(vec![Sel::new(a, b)], &d.doc);
        }
        v.drag = Drag::LineNumbers { anchor_line: line };
        return;
    }
    if !g.text.contains(pos) {
        return;
    }
    let pos_c = v.xy_to_pos(&d.doc, pos);
    let (line, col) = d.doc.pos_to_lc(pos_c);
    if button == MouseButton::Middle {
        // Paste the primary selection, like every Linux program.
        if let Some(t) = cx.primary() {
            v.set_sels(vec![Sel::caret(pos_c)], &d.doc);
            let e = edit::replace_selections(&d.doc, &v.sels, &[t], EditKind::Other);
            apply(wb, cx, e);
        }
        return;
    }
    if button == MouseButton::Right {
        if !v
            .sels
            .iter()
            .any(|s| pos_c >= s.start() && pos_c <= s.end() && !s.is_empty())
        {
            v.set_sels(vec![Sel::caret(pos_c)], &d.doc);
        }
        crate::wb::overlay::editor_context(wb, pos);
        return;
    }
    // Ctrl+click: links and definitions.
    let add_mod = if multi_alt { mods.alt } else { mods.ctrl };
    let link_mod = if multi_alt { mods.ctrl } else { mods.alt };
    if link_mod && !mods.shift {
        if let Some(url) = link_at(&d.doc, pos_c) {
            open_url(&url);
            return;
        }
        v.set_sels(vec![Sel::caret(pos_c)], &d.doc);
        let doc_id = v.doc;
        lsp_ui::goto(wb, cx, doc_id, "textDocument/definition", false, false);
        return;
    }
    if mods.alt && mods.shift {
        v.drag = Drag::Column {
            anchor: (line, d.doc.visual_col(line, col)),
        };
        v.set_sels(vec![Sel::caret(pos_c)], &d.doc);
        return;
    }
    d.doc.seal_undo();
    match clicks {
        2 => {
            let (a, b) = edit::word_at(&d.doc, pos_c).unwrap_or((pos_c, pos_c));
            let mut sels = if add_mod { v.sels.clone() } else { Vec::new() };
            sels.push(Sel::new(a, b));
            v.set_sels(sels, &d.doc);
            v.drag = Drag::Select {
                anchor: a,
                unit: 2,
                origin: (a, b),
            };
        }
        n if n >= 3 => {
            let a = d.doc.line_start(line);
            let b = if line + 1 < d.doc.len_lines() {
                d.doc.line_start(line + 1)
            } else {
                d.doc.len_chars()
            };
            v.set_sels(vec![Sel::new(a, b)], &d.doc);
            v.drag = Drag::Select {
                anchor: a,
                unit: 3,
                origin: (a, b),
            };
        }
        _ => {
            if add_mod {
                let mut sels = v.sels.clone();
                if let Some(i) = sels.iter().position(|s| s.is_empty() && s.head == pos_c) {
                    if sels.len() > 1 {
                        sels.remove(i);
                    }
                } else {
                    sels.push(Sel::caret(pos_c));
                }
                v.set_sels(sels, &d.doc);
            } else if mods.shift {
                let anchor = v.primary_sel().anchor;
                v.set_sels(vec![Sel::new(anchor, pos_c)], &d.doc);
            } else {
                v.set_sels(vec![Sel::caret(pos_c)], &d.doc);
            }
            let anchor = v.primary_sel().anchor;
            v.drag = Drag::Select {
                anchor,
                unit: 1,
                origin: (pos_c, pos_c),
            };
        }
    }
    v.want_vcol = None;
    let _ = surround;
}

fn minimap_to(v: &mut TextView, pos: Point) {
    let g = v.geo;
    let frac = ((pos.y - g.minimap.y) / g.minimap.h).clamp(0.0, 1.0);
    let rows = v.rows.len() as f32;
    let visible = g.text.h / g.line_h;
    let cap = g.minimap.h / 2.0;
    let target = if rows <= cap {
        (pos.y - g.minimap.y) / 2.0 - visible / 2.0
    } else {
        frac * rows - visible / 2.0
    };
    v.scroll_y = (target.max(0.0)) * g.line_h;
}

pub fn drag(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    let gi = wb.active_group;
    let is_dual = matches!(
        wb.groups[gi].active_tab().map(|t| &t.content),
        Some(Content::Dual(_))
    );
    if is_dual {
        crate::wb::dual::drag(wb, cx, pos);
        return;
    }
    let Some((v, d)) = view_at(wb, gi) else {
        crate::wb::pages::drag(wb, cx, pos);
        return;
    };
    v.hover_point = Some(pos);
    let g = v.geo;
    match v.drag {
        Drag::Scrollbar { grab } => {
            let lh = g.line_h;
            let content = (v.rows.len() as f32 * lh + g.text.h).max(g.text.h);
            let h = (g.vscroll.h * g.text.h / content).max(20.0);
            let frac = ((pos.y - grab - g.vscroll.y) / (g.vscroll.h - h).max(1.0)).clamp(0.0, 1.0);
            v.scroll_y = frac * (content - g.text.h);
        }
        Drag::HScrollbar { grab } => {
            let w = (g.hscroll.w * g.hscroll.w / g.max_width).max(20.0);
            let frac = ((pos.x - grab - g.hscroll.x) / (g.hscroll.w - w).max(1.0)).clamp(0.0, 1.0);
            v.scroll_x = frac * (g.max_width - g.hscroll.w);
        }
        Drag::Minimap => minimap_to(v, pos),
        Drag::Select {
            anchor,
            unit,
            origin,
        } => {
            let p = v.xy_to_pos(&d.doc, pos);
            let (a, h) = match unit {
                2 => {
                    let (ws, we) = edit::word_at(&d.doc, p).unwrap_or((p, p));
                    if p < origin.0 {
                        (origin.1, ws)
                    } else {
                        (origin.0, we.max(p))
                    }
                }
                3 => {
                    let l = d.doc.char_to_line(p);
                    if p < origin.0 {
                        (origin.1, d.doc.line_start(l))
                    } else {
                        let e = if l + 1 < d.doc.len_lines() {
                            d.doc.line_start(l + 1)
                        } else {
                            d.doc.len_chars()
                        };
                        (origin.0, e)
                    }
                }
                _ => (anchor, p),
            };
            let mut sels = v.sels.clone();
            if let Some(last) = sels.get_mut(v.primary) {
                *last = Sel::new(a, h);
            }
            v.sels = sels;
            // Scroll at the edges.
            if pos.y < g.text.y {
                v.scroll_y = (v.scroll_y - g.line_h).max(0.0);
            } else if pos.y > g.text.bottom() {
                v.scroll_y += g.line_h;
            }
            if pos.x > g.text.right() {
                v.scroll_x += g.char_w * 2.0;
            } else if pos.x < g.text.x {
                v.scroll_x = (v.scroll_x - g.char_w * 2.0).max(0.0);
            }
        }
        Drag::Column { anchor } => {
            let (l2, c2) = v.xy_to_lc(&d.doc, pos);
            let v2 = d.doc.visual_col(l2, c2);
            let (la, lb) = (anchor.0.min(l2), anchor.0.max(l2));
            let mut sels = Vec::new();
            for l in la..=lb {
                let ca = d.doc.col_from_visual(l, anchor.1);
                let cb = d.doc.col_from_visual(l, v2);
                sels.push(Sel::new(d.doc.lc_to_pos(l, ca), d.doc.lc_to_pos(l, cb)));
            }
            v.sels = sels;
            v.primary = v.sels.len().saturating_sub(1);
        }
        Drag::LineNumbers { anchor_line } => {
            let (l, _) = v.xy_to_lc(&d.doc, Point::new(g.text.x, pos.y));
            let (a, b) = (anchor_line.min(l), anchor_line.max(l));
            let s = d.doc.line_start(a);
            let e = if b + 1 < d.doc.len_lines() {
                d.doc.line_start(b + 1)
            } else {
                d.doc.len_chars()
            };
            v.sels = vec![if l < anchor_line {
                Sel::new(e, s)
            } else {
                Sel::new(s, e)
            }];
            v.primary = 0;
        }
        Drag::None => {}
    }
    cx.request_paint();
}

pub fn release(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, _button: MouseButton) {
    let gi = wb.active_group;
    if matches!(
        wb.groups[gi].active_tab().map(|t| &t.content),
        Some(Content::Dual(_))
    ) {
        crate::wb::dual::release(wb, cx, pos);
        return;
    }
    let Some((v, d)) = view_at(wb, gi) else {
        crate::wb::pages::release(wb, cx, pos);
        return;
    };
    let was_select = matches!(
        v.drag,
        Drag::Select { .. } | Drag::Column { .. } | Drag::LineNumbers { .. }
    );
    v.drag = Drag::None;
    let mut sels = v.sels.clone();
    crate::text::buffer::normalize(&mut sels);
    v.sels = sels;
    v.primary = v.primary.min(v.sels.len().saturating_sub(1));
    // The selection becomes the primary selection of the desktop.
    if was_select {
        let p = v.primary_sel();
        if !p.is_empty() {
            cx.set_primary(d.doc.slice(p.start(), p.end()));
        }
    }
}

pub fn scroll(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point, dx: f32, dy: f32, glide: bool) {
    let wheel_zoom = wb.settings.bool("editor.mouseWheelZoom");
    let ctrl = cx.mods().ctrl;
    let shift = cx.mods().shift;
    if ctrl && wheel_zoom {
        let cmd = if dy > 0.0 {
            "editor.action.fontZoomIn"
        } else {
            "editor.action.fontZoomOut"
        };
        wb.run(cx, cmd, None);
        return;
    }
    for gi in 0..wb.groups.len() {
        if !wb.groups[gi].rect.contains(pos) {
            continue;
        }
        if let Some((v, _)) = view_at(wb, gi) {
            v.hover = None;
            if shift {
                v.scroll_x = (v.scroll_x - dy).max(0.0);
                v.clamp_scroll(true);
            } else if glide && dx == 0.0 {
                // A wheel step glides like the scroll areas of Orbit.
                let from = v.scroll_y;
                let base = v.glide.map_or(from, |g| g.1);
                v.scroll_y = (base - dy).max(0.0);
                v.clamp_scroll(true);
                let to = v.scroll_y;
                v.scroll_y = from;
                v.glide = Some((from, to, Instant::now(), from));
                cx.animate();
            } else {
                v.glide = None;
                v.scroll_y = (v.scroll_y - dy).max(0.0);
                v.scroll_x = (v.scroll_x - dx).max(0.0);
                v.clamp_scroll(true);
            }
        } else if matches!(
            wb.groups[gi].active_tab().map(|t| &t.content),
            Some(Content::Dual(_))
        ) {
            crate::wb::dual::scroll(wb, pos, dy);
        } else {
            crate::wb::pages::scroll(wb, gi, dy);
        }
    }
}

/// Pointer moved without a button: hover state, link underline.
pub fn hover(wb: &mut Workbench, cx: &mut Cx<'_>, pos: Point) {
    let ctrl = cx.mods().ctrl;
    for gi in 0..wb.groups.len() {
        let inside = wb.groups[gi].rect.contains(pos);
        let Some((v, d)) = view_at(wb, gi) else {
            continue;
        };
        if !inside {
            if v.hover_point.is_some() {
                v.hover_point = None;
            }
            continue;
        }
        v.hover_point = Some(pos);
        v.ctrl_link = None;
        if v.geo.text.contains(pos) {
            let p = v.xy_to_pos(&d.doc, pos);
            if ctrl {
                if let Some(r) = edit::word_at(&d.doc, p) {
                    v.ctrl_link = Some(r);
                }
            }
            // Restart the hover timer when moving to another word.
            let word = edit::word_at(&d.doc, p);
            let same = v
                .hover
                .as_ref()
                .is_some_and(|h| word.is_some_and(|(a, b)| h.pos >= a && h.pos <= b));
            if !same {
                v.hover = None;
                v.hover_since = Some(Instant::now());
            }
        } else {
            v.hover_since = None;
        }
    }
}

/// Show hovers after the delay.
pub fn hover_tick(wb: &mut Workbench, cx: &mut Cx<'_>) {
    if !wb.settings.bool("editor.hover.enabled") || wb.quick.is_some() {
        return;
    }
    let delay = Duration::from_millis(wb.settings.num("editor.hover.delay").max(50.0) as u64);
    let gi = wb.active_group;
    let Some((v, d)) = view_at(wb, gi) else {
        return;
    };
    let (Some(since), Some(pt)) = (v.hover_since, v.hover_point) else {
        return;
    };
    if since.elapsed() < delay || v.hover.is_some() || !v.geo.text.contains(pt) {
        return;
    }
    v.hover_since = None;
    let pos = v.xy_to_pos(&d.doc, pt);
    let doc_id = v.doc;
    // Diagnostics under the pointer show right away; the server adds more.
    let (line, col) = d.doc.pos_to_lc(pos);
    let diag_text: Vec<String> = d
        .diags
        .iter()
        .filter(|x| {
            (x.start.0 < line || (x.start.0 == line && x.start.1 <= col))
                && (x.end.0 > line || (x.end.0 == line && x.end.1 >= col))
        })
        .map(|x| {
            if x.source.is_empty() {
                x.message.clone()
            } else {
                format!("{} ({})", x.message, x.source)
            }
        })
        .collect();
    if !diag_text.is_empty() {
        v.hover = Some(crate::wb::editor::HoverInfo {
            text: diag_text.join("\n\n"),
            pos,
            anchor: pt,
            at: Instant::now(),
        });
    }
    lsp_ui::request_hover(wb, doc_id, pos, pt);
    cx.request_paint();
}

/// URL at a position, for Ctrl+click.
pub fn link_at(doc: &crate::text::Document, pos: usize) -> Option<String> {
    let line = doc.char_to_line(pos);
    let text = doc.line(line);
    let col = pos - doc.line_start(line);
    let re = regex::Regex::new(r#"(https?|file|mailto):[^\s"'<>()\[\]{}]+"#).ok()?;
    for m in re.find_iter(&text) {
        let s = text[..m.start()].chars().count();
        let e = s + m.as_str().chars().count();
        if col >= s && col <= e {
            return Some(m.as_str().trim_end_matches(['.', ',', ';', ':']).to_owned());
        }
    }
    None
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Word based completion items from open documents.
pub fn word_items(wb: &Workbench, doc_id: u64, prefix: &str) -> Vec<CompletionItem> {
    let mode = wb.settings.str("editor.wordBasedSuggestions");
    if mode == "off" {
        return Vec::new();
    }
    let lang = wb
        .docs
        .get(&doc_id)
        .map(|d| d.doc.lang.clone())
        .unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (id, d) in &wb.docs {
        let include = match mode.as_str() {
            "currentDocument" => *id == doc_id,
            "matchingDocuments" => d.doc.lang == lang,
            _ => true,
        };
        if !include || d.doc.len_chars() > 3_000_000 {
            continue;
        }
        let text = d.doc.text();
        for w in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if w.len() < 2 || w == prefix || w.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                continue;
            }
            if seen.insert(w.to_owned()) {
                out.push(CompletionItem {
                    label: w.to_owned(),
                    detail: String::new(),
                    insert: w.to_owned(),
                    snippet: false,
                    kind: 1,
                    sort: format!("z{w}"),
                    filter: w.to_owned(),
                    replace_from: None,
                    doc: String::new(),
                    data: None,
                });
                if out.len() > 5000 {
                    return out;
                }
            }
        }
    }
    out
}

/// Show a completion list built from `items`.
pub fn show_completion(wb: &mut Workbench, items: Vec<CompletionItem>) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let (start, word) = v.word_before(&d.doc);
    let (x, y) = v.pos_to_xy(&d.doc, start);
    v.completion = Some(Completion {
        items,
        shown: Vec::new(),
        selected: 0,
        scroll: 0,
        word_start: start,
        anchor: Point::new(x, y + v.geo.line_h),
        details: false,
    });
    filter_completion(v, &word);
}

/// One frame of the wheel glides; true while one still runs.
pub fn animate(wb: &mut Workbench, cx: &mut Cx<'_>, now: Instant) -> bool {
    let dur = cx.theme().fast().as_secs_f32().max(0.05);
    let mut running = false;
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            let Content::Text(v) = &mut t.content else {
                continue;
            };
            let Some((from, to, start, last)) = v.glide else {
                continue;
            };
            if (v.scroll_y - last).abs() > 0.5 {
                // Something else moved the view (caret, search): it wins.
                v.glide = None;
                continue;
            }
            let k = (now.saturating_duration_since(start).as_secs_f32() / dur).min(1.0);
            let ease = 1.0 - (1.0 - k).powi(3);
            v.scroll_y = from + (to - from) * ease;
            if k >= 1.0 {
                v.scroll_y = to;
                v.glide = None;
            } else {
                v.glide = Some((from, to, start, v.scroll_y));
                running = true;
            }
            cx.request_paint();
        }
    }
    running
}
