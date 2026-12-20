// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Editing operations on a document and its selections. Every operation
//! returns the changes, the selections after them and the undo kind; the
//! caller applies them, so all of this is testable without a window.

use super::buffer::{map_pos, normalize, Change, Document, EditKind, Sel};
use super::{class, CharClass};
use crate::lang;

/// Result of an editing operation.
pub struct Edit {
    pub changes: Vec<Change>,
    pub sels: Vec<Sel>,
    pub kind: EditKind,
}

impl Edit {
    fn new(changes: Vec<Change>, sels: Vec<Sel>, kind: EditKind) -> Self {
        Self {
            changes,
            sels,
            kind,
        }
    }
}

/// Apply an edit to the document and return the new selections.
pub fn commit(doc: &mut Document, before: &[Sel], mut edit: Edit) -> Vec<Sel> {
    normalize(&mut edit.sels);
    let mut changes = edit.changes;
    changes.sort_by_key(|c| (c.start, c.end));
    changes.dedup_by(|b, a| a.start == b.start && a.end == b.end && a.text == b.text);
    doc.apply(changes, before, &edit.sels, edit.kind);
    edit.sels
}

/// Each selection replaced by text; with one text per selection when the
/// count matches (multi-cursor paste).
pub fn replace_selections(doc: &Document, sels: &[Sel], texts: &[String], kind: EditKind) -> Edit {
    let mut changes = Vec::new();
    for (i, s) in sels.iter().enumerate() {
        let t = if texts.len() == sels.len() {
            texts[i].clone()
        } else {
            texts.join("\n")
        };
        changes.push(Change::new(s.start(), s.end(), t));
    }
    let _ = doc;
    let after = changes
        .iter()
        .map(|c| Sel::caret(map_pos(&changes, c.end, true)))
        .collect();
    Edit::new(changes, after, kind)
}

/// Typing: auto-closing pairs, typing over a closing character and
/// surrounding a selection with brackets or quotes.
pub fn type_text(doc: &Document, sels: &[Sel], text: &str, auto_close: bool) -> Edit {
    let pairs = lang::auto_close(&doc.lang);
    let single = {
        let mut cs = text.chars();
        match (cs.next(), cs.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    let mut changes = Vec::new();
    // Where each caret ends, as (offset in old text, extra chars after).
    let mut ends: Vec<(usize, usize, Option<usize>)> = Vec::new();
    for s in sels {
        if let (Some(c), true) = (single, auto_close) {
            // Surround a selection.
            if !s.is_empty() {
                if let Some((open, close)) = pairs.iter().find(|(o, _)| *o == c) {
                    changes.push(Change::insert(s.start(), open.to_string()));
                    changes.push(Change::insert(s.end(), close.to_string()));
                    ends.push((s.start(), 1, Some(s.end())));
                    continue;
                }
            }
            // Type over the closing character that was inserted.
            if s.is_empty()
                && pairs.iter().any(|(_, cl)| *cl == c)
                && doc.char_at(s.head) == Some(c)
            {
                let is_quote = pairs.iter().any(|(o, cl)| o == cl && *cl == c);
                let prev = s.head.checked_sub(1).and_then(|p| doc.char_at(p));
                if !is_quote || prev.is_some_and(|p| p != ' ') {
                    ends.push((s.head + 1, 0, None));
                    continue;
                }
            }
            if s.is_empty() {
                if let Some((open, close)) = pairs.iter().find(|(o, _)| *o == c) {
                    let next = doc.char_at(s.head);
                    let prev = s.head.checked_sub(1).and_then(|p| doc.char_at(p));
                    let next_ok = next.is_none_or(|n| n.is_whitespace() || ")]};,>".contains(n));
                    let quote = open == close;
                    let prev_ok =
                        !quote || prev.is_none_or(|p| !super::is_word_char(p) && p != *open);
                    if next_ok && prev_ok {
                        changes.push(Change::insert(s.head, format!("{open}{close}")));
                        ends.push((s.head, 1, None));
                        continue;
                    }
                }
            }
        }
        changes.push(Change::new(s.start(), s.end(), text));
        ends.push((s.end(), 0, None));
    }
    let mut sorted = changes.clone();
    sorted.sort_by_key(|c| (c.start, c.end));
    let new_sels = ends
        .iter()
        .map(|(pos, extra, sel_end)| {
            if let Some(end) = sel_end {
                // Keep the surrounded text selected.
                let a = map_pos(&sorted, *pos, true);
                let b = map_pos(&sorted, *end, false);
                Sel::new(a, b)
            } else if *extra > 0 {
                Sel::caret(map_pos(&sorted, *pos, false) + extra)
            } else {
                Sel::caret(map_pos(&sorted, *pos, true))
            }
        })
        .collect();
    Edit::new(sorted, new_sels, EditKind::Typing)
}

/// Enter with automatic indentation.
pub fn newline(doc: &Document, sels: &[Sel]) -> Edit {
    let language = lang::by_id(&doc.lang).unwrap_or_else(lang::plaintext);
    let unit = doc.indent_unit();
    let eol = "\n";
    let mut changes = Vec::new();
    let mut carets = Vec::new();
    for s in sels {
        let (line, col) = doc.pos_to_lc(s.start());
        let text = doc.line(line);
        let indent: String = text
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let before: String = text.chars().take(col).collect();
        let trimmed = before.trim_end();
        let mut extra = String::new();
        if language.indent_after.iter().any(|t| trimmed.ends_with(t)) {
            extra = unit.clone();
        }
        let next = doc.char_at(s.end());
        let prev = trimmed.chars().last();
        let between = matches!(
            (prev, next),
            (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')'))
        );
        // Leading whitespace right after the caret is swallowed.
        let mut end = s.end();
        while doc.char_at(end).is_some_and(|c| c == ' ' || c == '\t')
            && col >= indent.chars().count()
        {
            end += 1;
        }
        let ind_len = if col < indent.chars().count() {
            before.chars().count()
        } else {
            indent.chars().count()
        };
        let base: String = indent.chars().take(ind_len).collect();
        if between {
            let ins = format!("{eol}{base}{extra}{eol}{base}");
            changes.push(Change::new(s.start(), end, ins));
            carets.push((s.start(), 1 + base.chars().count() + extra.chars().count()));
        } else {
            let ins = format!("{eol}{base}{extra}");
            let n = ins.chars().count();
            changes.push(Change::new(s.start(), end, ins));
            carets.push((s.start(), n));
        }
    }
    let after = carets
        .iter()
        .map(|(start, n)| Sel::caret(map_pos(&changes, *start, false) + n))
        .collect();
    Edit::new(changes, after, EditKind::Other)
}

/// Backspace: deletes a whole indent step in leading spaces and the
/// closing half of an empty pair.
pub fn backspace(doc: &Document, sels: &[Sel]) -> Edit {
    let pairs = lang::auto_close(&doc.lang);
    let mut changes = Vec::new();
    for s in sels {
        if !s.is_empty() {
            changes.push(Change::delete(s.start(), s.end()));
            continue;
        }
        if s.head == 0 {
            continue;
        }
        let (line, col) = doc.pos_to_lc(s.head);
        let text = doc.line(line);
        let before: String = text.chars().take(col).collect();
        if doc.insert_spaces && !before.is_empty() && before.chars().all(|c| c == ' ') {
            let n = (col - 1) % doc.tab_size.max(1) + 1;
            changes.push(Change::delete(s.head - n.min(col), s.head));
            continue;
        }
        let prev = doc.char_at(s.head - 1);
        let next = doc.char_at(s.head);
        if let (Some(p), Some(n)) = (prev, next) {
            if pairs.iter().any(|(o, c)| *o == p && *c == n) {
                changes.push(Change::delete(s.head - 1, s.head + 1));
                continue;
            }
        }
        changes.push(Change::delete(s.head - 1, s.head));
    }
    changes.sort_by_key(|c| c.start);
    dedup_overlaps(&mut changes);
    let after = changes
        .iter()
        .map(|c| Sel::caret(map_pos(&changes, c.start, false)))
        .collect();
    let after = if changes.is_empty() {
        sels.to_vec()
    } else {
        after
    };
    Edit::new(changes, after, EditKind::Deleting)
}

pub fn delete_forward(doc: &Document, sels: &[Sel]) -> Edit {
    let n = doc.len_chars();
    let mut changes: Vec<Change> = sels
        .iter()
        .filter_map(|s| {
            if !s.is_empty() {
                Some(Change::delete(s.start(), s.end()))
            } else if s.head < n {
                Some(Change::delete(s.head, s.head + 1))
            } else {
                None
            }
        })
        .collect();
    changes.sort_by_key(|c| c.start);
    dedup_overlaps(&mut changes);
    let after = changes
        .iter()
        .map(|c| Sel::caret(map_pos(&changes, c.start, false)))
        .collect();
    let after = if changes.is_empty() {
        sels.to_vec()
    } else {
        after
    };
    Edit::new(changes, after, EditKind::Deleting)
}

fn dedup_overlaps(changes: &mut Vec<Change>) {
    let mut out: Vec<Change> = Vec::with_capacity(changes.len());
    for c in changes.drain(..) {
        if let Some(last) = out.last_mut() {
            if c.start < last.end {
                last.end = last.end.max(c.end);
                continue;
            }
        }
        out.push(c);
    }
    *changes = out;
}

/// Offset of the start of the word left of `pos`.
pub fn word_left(doc: &Document, pos: usize) -> usize {
    let mut p = pos;
    while p > 0
        && doc
            .char_at(p - 1)
            .is_some_and(|c| class(c) == CharClass::Space)
    {
        p -= 1;
    }
    if p > 0 && doc.char_at(p - 1) == Some('\n') {
        return if p == pos { p - 1 } else { p };
    }
    let Some(c) = p.checked_sub(1).and_then(|q| doc.char_at(q)) else {
        return p;
    };
    let k = class(c);
    while p > 0 && doc.char_at(p - 1).is_some_and(|c| class(c) == k) {
        p -= 1;
    }
    p
}

/// Offset of the end of the word right of `pos`.
pub fn word_right(doc: &Document, pos: usize) -> usize {
    let n = doc.len_chars();
    let mut p = pos;
    while p < n && doc.char_at(p).is_some_and(|c| class(c) == CharClass::Space) {
        p += 1;
    }
    if doc.char_at(p) == Some('\n') {
        return if p == pos { p + 1 } else { p };
    }
    let Some(c) = doc.char_at(p) else {
        return p;
    };
    let k = class(c);
    while p < n && doc.char_at(p).is_some_and(|c| class(c) == k) {
        p += 1;
    }
    p
}

/// The word around `pos`, as a range.
pub fn word_at(doc: &Document, pos: usize) -> Option<(usize, usize)> {
    let is_w = |p: usize| doc.char_at(p).is_some_and(super::is_word_char);
    let mut s = pos;
    let mut e = pos;
    if !is_w(pos) && !(pos > 0 && is_w(pos - 1)) {
        return None;
    }
    while s > 0 && is_w(s - 1) {
        s -= 1;
    }
    while is_w(e) {
        e += 1;
    }
    (e > s).then_some((s, e))
}

pub fn delete_word(doc: &Document, sels: &[Sel], left: bool) -> Edit {
    let mut changes: Vec<Change> = sels
        .iter()
        .map(|s| {
            if !s.is_empty() {
                Change::delete(s.start(), s.end())
            } else if left {
                Change::delete(word_left(doc, s.head), s.head)
            } else {
                Change::delete(s.head, word_right(doc, s.head))
            }
        })
        .filter(|c| c.end > c.start)
        .collect();
    changes.sort_by_key(|c| c.start);
    dedup_overlaps(&mut changes);
    let after = changes
        .iter()
        .map(|c| Sel::caret(map_pos(&changes, c.start, false)))
        .collect();
    let after = if changes.is_empty() {
        sels.to_vec()
    } else {
        after
    };
    Edit::new(changes, after, EditKind::Deleting)
}

/// Lines touched by the selections, sorted and unique.
pub fn selected_lines(doc: &Document, sels: &[Sel]) -> Vec<usize> {
    let mut lines = Vec::new();
    for s in sels {
        let a = doc.char_to_line(s.start());
        let mut b = doc.char_to_line(s.end());
        if b > a && doc.pos_to_lc(s.end()).1 == 0 {
            b -= 1;
        }
        lines.extend(a..=b);
    }
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// Map selections through changes, keeping anchors and heads.
fn remap(changes: &[Change], sels: &[Sel]) -> Vec<Sel> {
    let mut sorted = changes.to_vec();
    sorted.sort_by_key(|c| c.start);
    super::buffer::map_sels(&sorted, sels)
}

/// Tab: indent selected lines, or insert spaces to the next tab stop.
pub fn tab(doc: &Document, sels: &[Sel]) -> Edit {
    let multi_line = sels
        .iter()
        .any(|s| doc.char_to_line(s.start()) != doc.char_to_line(s.end()));
    if multi_line {
        return indent_lines(doc, sels);
    }
    let mut texts = Vec::new();
    for s in sels {
        if doc.insert_spaces {
            let (line, col) = doc.pos_to_lc(s.start());
            let v = doc.visual_col(line, col);
            let n = doc.tab_size - v % doc.tab_size.max(1);
            texts.push(" ".repeat(n));
        } else {
            texts.push("\t".into());
        }
    }
    replace_selections(doc, sels, &texts, EditKind::Typing)
}

pub fn indent_lines(doc: &Document, sels: &[Sel]) -> Edit {
    let unit = doc.indent_unit();
    let changes: Vec<Change> = selected_lines(doc, sels)
        .into_iter()
        .filter(|l| doc.line_len(*l) > 0)
        .map(|l| Change::insert(doc.line_start(l), unit.clone()))
        .collect();
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

pub fn outdent_lines(doc: &Document, sels: &[Sel]) -> Edit {
    let mut changes = Vec::new();
    for l in selected_lines(doc, sels) {
        let text = doc.line(l);
        let mut n = 0;
        if text.starts_with('\t') {
            n = 1;
        } else {
            for c in text.chars().take(doc.tab_size) {
                if c == ' ' {
                    n += 1;
                } else {
                    break;
                }
            }
        }
        if n > 0 {
            let s = doc.line_start(l);
            changes.push(Change::delete(s, s + n));
        }
    }
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

/// Toggle line comments; languages without them get block comments.
pub fn toggle_line_comment(doc: &Document, sels: &[Sel]) -> Edit {
    let language = lang::by_id(&doc.lang).unwrap_or_else(lang::plaintext);
    let Some(token) = language.line_comment else {
        return toggle_block_comment(doc, sels);
    };
    let lines: Vec<usize> = selected_lines(doc, sels);
    let nonblank: Vec<usize> = lines
        .iter()
        .copied()
        .filter(|l| !doc.line(*l).trim().is_empty())
        .collect();
    let all_commented = !nonblank.is_empty()
        && nonblank
            .iter()
            .all(|l| doc.line(*l).trim_start().starts_with(token));
    let min_indent = nonblank
        .iter()
        .map(|l| doc.indent_of(*l).chars().count())
        .min()
        .unwrap_or(0);
    let mut changes = Vec::new();
    for l in if nonblank.is_empty() {
        lines.clone()
    } else {
        nonblank
    } {
        let text = doc.line(l);
        let start = doc.line_start(l);
        if all_commented {
            let lead = text.chars().take_while(|c| c.is_whitespace()).count();
            let tlen = token.chars().count();
            let mut n = tlen;
            if text.chars().nth(lead + tlen) == Some(' ') {
                n += 1;
            }
            changes.push(Change::delete(start + lead, start + lead + n));
        } else {
            changes.push(Change::insert(start + min_indent, format!("{token} ")));
        }
    }
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

pub fn toggle_block_comment(doc: &Document, sels: &[Sel]) -> Edit {
    let language = lang::by_id(&doc.lang).unwrap_or_else(lang::plaintext);
    let Some((open, close)) = language.block_comment else {
        return Edit::new(Vec::new(), sels.to_vec(), EditKind::Other);
    };
    let mut changes = Vec::new();
    for s in sels {
        let (a, b) = if s.is_empty() {
            let l = doc.char_to_line(s.head);
            (doc.line_start(l), doc.line_end(l))
        } else {
            (s.start(), s.end())
        };
        let text = doc.slice(a, b);
        let t = text.trim();
        if t.starts_with(open) && t.ends_with(close) && t.len() >= open.len() + close.len() {
            let lead = text.chars().take_while(|c| c.is_whitespace()).count();
            let trail = text.chars().rev().take_while(|c| c.is_whitespace()).count();
            let os = a + lead;
            let mut oe = os + open.chars().count();
            if doc.char_at(oe) == Some(' ') {
                oe += 1;
            }
            let ce = b - trail;
            let mut cs = ce - close.chars().count();
            if cs > oe && doc.char_at(cs - 1) == Some(' ') {
                cs -= 1;
            }
            changes.push(Change::delete(os, oe));
            changes.push(Change::delete(cs, ce));
        } else {
            changes.push(Change::insert(a, format!("{open} ")));
            changes.push(Change::insert(b, format!(" {close}")));
        }
    }
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

/// Move the selected lines up or down by one.
pub fn move_lines(doc: &Document, sels: &[Sel], up: bool) -> Edit {
    let lines = selected_lines(doc, sels);
    let (Some(&first), Some(&last)) = (lines.first(), lines.last()) else {
        return Edit::new(Vec::new(), sels.to_vec(), EditKind::Other);
    };
    let total = doc.len_lines();
    let last_real = if total > 1 && doc.line_len(total - 1) == 0 && doc.len_chars() > 0 {
        total - 1
    } else {
        total
    };
    if (up && first == 0) || (!up && last + 1 >= last_real) {
        return Edit::new(Vec::new(), sels.to_vec(), EditKind::Other);
    }
    let block: Vec<String> = (first..=last).map(|l| doc.line(l)).collect();
    let (start, end, text, shift) = if up {
        let other = doc.line(first - 1);
        let s = doc.line_start(first - 1);
        let e = doc.line_end(last);
        (
            s,
            e,
            format!("{}\n{}", block.join("\n"), other),
            -(other.chars().count() as isize + 1),
        )
    } else {
        let other = doc.line(last + 1);
        let s = doc.line_start(first);
        let e = doc.line_end(last + 1);
        (
            s,
            e,
            format!("{}\n{}", other, block.join("\n")),
            other.chars().count() as isize + 1,
        )
    };
    let after = sels
        .iter()
        .map(|s| {
            let f = |p: usize| (p as isize + shift).max(0) as usize;
            Sel::new(f(s.anchor), f(s.head))
        })
        .collect();
    Edit::new(vec![Change::new(start, end, text)], after, EditKind::Other)
}

/// Duplicate the selected lines above or below.
pub fn copy_lines(doc: &Document, sels: &[Sel], up: bool) -> Edit {
    let lines = selected_lines(doc, sels);
    let (Some(&first), Some(&last)) = (lines.first(), lines.last()) else {
        return Edit::new(Vec::new(), sels.to_vec(), EditKind::Other);
    };
    let block: Vec<String> = (first..=last).map(|l| doc.line(l)).collect();
    let text = block.join("\n");
    let len = text.chars().count() as isize + 1;
    if up {
        let at = doc.line_start(first);
        let ch = Change::insert(at, format!("{text}\n"));
        Edit::new(vec![ch], sels.to_vec(), EditKind::Other)
    } else {
        let at = doc.line_end(last);
        let ch = Change::insert(at, format!("\n{text}"));
        let after = sels
            .iter()
            .map(|s| {
                Sel::new(
                    (s.anchor as isize + len) as usize,
                    (s.head as isize + len) as usize,
                )
            })
            .collect();
        Edit::new(vec![ch], after, EditKind::Other)
    }
}

pub fn delete_lines(doc: &Document, sels: &[Sel]) -> Edit {
    let lines = selected_lines(doc, sels);
    let mut changes = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for l in lines {
        if let Some(last) = ranges.last_mut() {
            if last.1 + 1 == l {
                last.1 = l;
                continue;
            }
        }
        ranges.push((l, l));
    }
    let total = doc.len_lines();
    for (a, b) in ranges {
        let s = doc.line_start(a);
        let e = if b + 1 < total {
            doc.line_start(b + 1)
        } else {
            doc.len_chars()
        };
        let s = if b + 1 >= total && a > 0 { s - 1 } else { s };
        changes.push(Change::delete(s, e));
    }
    let after = changes
        .iter()
        .map(|c| {
            let p = map_pos(&changes, c.start, false);
            Sel::caret(p)
        })
        .collect();
    Edit::new(changes, after, EditKind::Other)
}

pub fn insert_line(doc: &Document, sels: &[Sel], above: bool) -> Edit {
    let mut changes = Vec::new();
    let mut carets = Vec::new();
    for s in sels {
        let l = doc.char_to_line(s.head);
        let indent = doc.indent_of(l);
        if above {
            let at = doc.line_start(l);
            changes.push(Change::insert(at, format!("{indent}\n")));
            carets.push((at, indent.chars().count(), true));
        } else {
            let at = doc.line_end(l);
            changes.push(Change::insert(at, format!("\n{indent}")));
            carets.push((at, indent.chars().count() + 1, false));
        }
    }
    let mut sorted = changes.clone();
    sorted.sort_by_key(|c| c.start);
    let after = carets
        .iter()
        .map(|(at, n, _)| Sel::caret(map_pos(&sorted, *at, false) + n))
        .collect();
    Edit::new(sorted, after, EditKind::Other)
}

pub fn join_lines(doc: &Document, sels: &[Sel]) -> Edit {
    let mut changes = Vec::new();
    for s in sels {
        let a = doc.char_to_line(s.start());
        let mut b = doc.char_to_line(s.end());
        if a == b {
            b = a + 1;
        }
        if b >= doc.len_lines() {
            continue;
        }
        for l in a..b {
            let end = doc.line_end(l);
            let next = doc.line(l + 1);
            let lead = next.chars().take_while(|c| c.is_whitespace()).count();
            let trail = doc
                .line(l)
                .chars()
                .rev()
                .take_while(|c| c.is_whitespace())
                .count();
            let sep = if next.trim().is_empty() { "" } else { " " };
            changes.push(Change::new(end - trail, end + 1 + lead, sep));
        }
    }
    changes.sort_by_key(|c| c.start);
    dedup_overlaps(&mut changes);
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

/// Apply a text transformation to every selection (or the word at an
/// empty one).
pub fn transform(doc: &Document, sels: &[Sel], f: impl Fn(&str) -> String) -> Edit {
    let mut changes = Vec::new();
    let mut new_sels = Vec::new();
    for s in sels {
        let (a, b) = if s.is_empty() {
            word_at(doc, s.head).unwrap_or((s.head, s.head))
        } else {
            (s.start(), s.end())
        };
        let t = f(&doc.slice(a, b));
        changes.push(Change::new(a, b, t));
        new_sels.push(*s);
    }
    let after = remap(&changes, &new_sels);
    Edit::new(changes, after, EditKind::Other)
}

pub fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
        }
        if !c.is_alphanumeric() {
            start = true;
        }
    }
    out
}

pub fn snake_case(s: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if c.is_uppercase() {
            if prev_lower {
                out.push('_');
            }
            out.extend(c.to_lowercase());
            prev_lower = false;
        } else if c == '-' || c == ' ' {
            out.push('_');
            prev_lower = false;
        } else {
            out.push(c);
            prev_lower = c.is_lowercase() || c.is_ascii_digit();
        }
    }
    out
}

pub fn camel_case(s: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for (i, c) in s.chars().enumerate() {
        if c == '_' || c == '-' || c == ' ' {
            up = i > 0;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else if i == 0 {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

pub fn kebab_case(s: &str) -> String {
    snake_case(s).replace('_', "-")
}

pub fn pascal_case(s: &str) -> String {
    let c = camel_case(s);
    let mut cs = c.chars();
    match cs.next() {
        Some(f) => f.to_uppercase().chain(cs).collect(),
        None => String::new(),
    }
}

/// Replace whole lines with a function of them (sorting, deduplicating).
pub fn transform_lines(
    doc: &Document,
    sels: &[Sel],
    f: impl Fn(Vec<String>) -> Vec<String>,
) -> Edit {
    let lines = selected_lines(doc, sels);
    let (first, last) = if lines.len() <= 1 {
        (0, doc.len_lines().saturating_sub(1))
    } else {
        (lines[0], lines[lines.len() - 1])
    };
    let block: Vec<String> = (first..=last).map(|l| doc.line(l)).collect();
    let out = f(block.clone());
    if out == block {
        return Edit::new(Vec::new(), sels.to_vec(), EditKind::Other);
    }
    let s = doc.line_start(first);
    let e = doc.line_end(last);
    let ch = Change::new(s, e, out.join("\n"));
    let after = remap(std::slice::from_ref(&ch), sels);
    Edit::new(vec![ch], after, EditKind::Other)
}

pub fn trim_trailing_whitespace(doc: &Document, sels: &[Sel]) -> Edit {
    let mut changes = Vec::new();
    for l in 0..doc.len_lines() {
        let text = doc.line(l);
        let trail = text
            .chars()
            .rev()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count();
        if trail > 0 {
            let e = doc.line_end(l);
            changes.push(Change::delete(e - trail, e));
        }
    }
    let after = remap(&changes, sels);
    Edit::new(changes, after, EditKind::Other)
}

/// Swap the characters around each caret.
pub fn transpose(doc: &Document, sels: &[Sel]) -> Edit {
    let mut changes = Vec::new();
    for s in sels {
        let (line, col) = doc.pos_to_lc(s.head);
        let len = doc.line_len(line);
        if len < 2 {
            continue;
        }
        let p = if col == len {
            s.head - 1
        } else {
            s.head.max(doc.line_start(line) + 1)
        };
        if let (Some(a), Some(b)) = (doc.char_at(p - 1), doc.char_at(p)) {
            changes.push(Change::new(p - 1, p + 1, format!("{b}{a}")));
        }
    }
    let after = sels
        .iter()
        .map(|s| {
            let (line, col) = doc.pos_to_lc(s.head);
            Sel::caret((s.head + usize::from(col < doc.line_len(line))).min(doc.len_chars()))
        })
        .collect();
    Edit::new(changes, after, EditKind::Other)
}

/// Copy text: selections, or whole lines for empty ones.
pub fn copy_text(doc: &Document, sels: &[Sel]) -> (String, bool) {
    if sels.iter().all(Sel::is_empty) {
        let mut out = String::new();
        let mut seen = Vec::new();
        for s in sels {
            let l = doc.char_to_line(s.head);
            if seen.contains(&l) {
                continue;
            }
            seen.push(l);
            out.push_str(&doc.line(l));
            out.push('\n');
        }
        return (out, true);
    }
    let parts: Vec<String> = sels
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| doc.slice(s.start(), s.end()))
        .collect();
    (parts.join("\n"), false)
}

/// Matching bracket of the one at or before `pos`.
pub fn matching_bracket(doc: &Document, pos: usize) -> Option<(usize, usize)> {
    let check = |p: usize| -> Option<(usize, usize)> {
        let c = doc.char_at(p)?;
        for (open, close) in lang::BRACKETS {
            if c == open {
                let mut depth = 0i32;
                let mut q = p;
                let limit = (p + 200_000).min(doc.len_chars());
                while q < limit {
                    let d = doc.char_at(q)?;
                    if d == open {
                        depth += 1;
                    } else if d == close {
                        depth -= 1;
                        if depth == 0 {
                            return Some((p, q));
                        }
                    }
                    q += 1;
                }
                return None;
            }
            if c == close {
                let mut depth = 0i32;
                let mut q = p as isize;
                let limit = p.saturating_sub(200_000) as isize;
                while q >= limit {
                    let d = doc.char_at(q as usize)?;
                    if d == close {
                        depth += 1;
                    } else if d == open {
                        depth -= 1;
                        if depth == 0 {
                            return Some((p, q as usize));
                        }
                    }
                    q -= 1;
                }
                return None;
            }
        }
        None
    };
    check(pos).or_else(|| pos.checked_sub(1).and_then(check))
}

/// The innermost bracket pair that encloses `start..end`.
pub fn enclosing_brackets(doc: &Document, start: usize, end: usize) -> Option<(usize, usize)> {
    let mut depth = [0i32; 3];
    let mut p = start;
    let limit = start.saturating_sub(100_000);
    while p > limit {
        p -= 1;
        let c = doc.char_at(p)?;
        for (i, (open, close)) in lang::BRACKETS.iter().enumerate() {
            if c == *close {
                depth[i] += 1;
            } else if c == *open {
                if depth[i] == 0 {
                    if let Some((_, m)) = matching_bracket(doc, p) {
                        if m >= end {
                            return Some((p, m));
                        }
                    }
                } else {
                    depth[i] -= 1;
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, sels: &[Sel], f: impl Fn(&Document, &[Sel]) -> Edit) -> (String, Vec<Sel>) {
        let mut d = Document::from_text(text);
        d.lang = "python".into();
        let e = f(&d, sels);
        let s = commit(&mut d, sels, e);
        (d.text(), s)
    }

    #[test]
    fn auto_close_and_type_over() {
        let (t, s) = run("x", &[Sel::caret(1)], |d, s| type_text(d, s, "(", true));
        assert_eq!(t, "x()");
        assert_eq!(s, vec![Sel::caret(2)]);
        let mut d = Document::from_text("x()");
        let e = type_text(&d, &[Sel::caret(2)], ")", true);
        let s = commit(&mut d, &[Sel::caret(2)], e);
        assert_eq!(d.text(), "x()");
        assert_eq!(s, vec![Sel::caret(3)]);
    }

    #[test]
    fn enter_indents_after_colon() {
        let (t, s) = run("def f():", &[Sel::caret(8)], newline);
        assert_eq!(t, "def f():\n    ");
        assert_eq!(s, vec![Sel::caret(13)]);
    }

    #[test]
    fn comment_toggle() {
        let (t, _) = run("a\n  b\n", &[Sel::new(0, 5)], toggle_line_comment);
        assert_eq!(t, "# a\n#   b\n");
        let (t, _) = run("# a\n# b\n", &[Sel::new(0, 6)], toggle_line_comment);
        assert_eq!(t, "a\nb\n");
    }

    #[test]
    fn move_line_down_and_up() {
        let (t, s) = run("one\ntwo\nthree", &[Sel::caret(1)], |d, s| {
            move_lines(d, s, false)
        });
        assert_eq!(t, "two\none\nthree");
        assert_eq!(s, vec![Sel::caret(5)]);
        let (t, _) = run("one\ntwo\nthree", &[Sel::caret(5)], |d, s| {
            move_lines(d, s, true)
        });
        assert_eq!(t, "two\none\nthree");
    }

    #[test]
    fn multi_cursor_typing() {
        let (t, s) = run("ab\ncd", &[Sel::caret(1), Sel::caret(4)], |d, s| {
            type_text(d, s, "X", true)
        });
        assert_eq!(t, "aXb\ncXd");
        assert_eq!(s, vec![Sel::caret(2), Sel::caret(6)]);
    }

    #[test]
    fn backspace_removes_indent_step() {
        let (t, _) = run("    a\n        x", &[Sel::caret(14)], backspace);
        assert_eq!(t, "    a\n    x");
    }

    #[test]
    fn brackets_match() {
        let d = Document::from_text("f(a[1], {b})");
        assert_eq!(matching_bracket(&d, 1), Some((1, 11)));
        assert_eq!(matching_bracket(&d, 12), Some((11, 1)));
    }

    #[test]
    fn cases() {
        assert_eq!(snake_case("helloWorldX"), "hello_world_x");
        assert_eq!(camel_case("hello_world"), "helloWorld");
        assert_eq!(pascal_case("hello_world"), "HelloWorld");
        assert_eq!(title_case("hello wORLD"), "Hello World");
    }
}
