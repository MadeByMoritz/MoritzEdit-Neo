// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The text of one open file: a rope, undo and redo, line endings,
//! encoding and the bookkeeping the highlighter and language servers need.

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use ropey::Rope;

/// Line ending written when saving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eol {
    Lf,
    CrLf,
}

impl Eol {
    pub fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Eol::Lf => "LF",
            Eol::CrLf => "CRLF",
        }
    }
}

/// A replacement of the characters `start..end` (char offsets in the text
/// before the edit) by `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl Change {
    pub fn new(start: usize, end: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }

    pub fn insert(at: usize, text: impl Into<String>) -> Self {
        Self::new(at, at, text)
    }

    pub fn delete(start: usize, end: usize) -> Self {
        Self::new(start, end, String::new())
    }
}

/// A selection as two char offsets; `head` is where the caret is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
}

impl Sel {
    pub fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// Sort selections and merge the ones that overlap or touch with content.
pub fn normalize(sels: &mut Vec<Sel>) {
    if sels.is_empty() {
        sels.push(Sel::caret(0));
        return;
    }
    sels.sort_by_key(|s| (s.start(), s.end()));
    let mut out: Vec<Sel> = Vec::with_capacity(sels.len());
    for s in sels.drain(..) {
        if let Some(last) = out.last_mut() {
            let overlap = s.start() < last.end()
                || (s.start() == last.end() && s.is_empty())
                || (s.start() == last.start());
            if overlap {
                let start = last.start().min(s.start());
                let end = last.end().max(s.end());
                *last = if last.reversed() {
                    Sel::new(end, start)
                } else {
                    Sel::new(start, end)
                };
                continue;
            }
        }
        out.push(s);
    }
    *sels = out;
}

/// Where `pos` ends up after `changes` (sorted, not overlapping, offsets
/// before the edit). `after` puts a position at an insertion behind it.
pub fn map_pos(changes: &[Change], pos: usize, after: bool) -> usize {
    let mut delta: isize = 0;
    for c in changes {
        let len = c.text.chars().count() as isize;
        if c.end < pos || (c.end == pos && c.start < pos) {
            delta += len - (c.end - c.start) as isize;
        } else if c.start <= pos && pos <= c.end {
            if c.start == pos && c.end == pos {
                if after {
                    delta += len;
                }
                break;
            }
            // Inside a replaced range: move to its end.
            return (c.start as isize + delta + len).max(0) as usize;
        } else {
            break;
        }
    }
    (pos as isize + delta).max(0) as usize
}

pub fn map_sels(changes: &[Change], sels: &[Sel]) -> Vec<Sel> {
    sels.iter()
        .map(|s| {
            Sel::new(
                map_pos(changes, s.anchor, true),
                map_pos(changes, s.head, true),
            )
        })
        .collect()
}

/// What kind of edit an undo step was, for grouping typing into one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Deleting,
    Other,
}

/// A change as a language server wants it: before the edit, in lines and
/// UTF-16 columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspChange {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub text: String,
}

#[derive(Debug, Clone)]
struct Step {
    /// Changes that undo this step, offsets in the text after the step.
    inverse: Vec<Change>,
    /// Changes that redo it, offsets before the step.
    forward: Vec<Change>,
}

#[derive(Debug, Clone)]
struct Entry {
    steps: Vec<Step>,
    before: Vec<Sel>,
    after: Vec<Sel>,
    kind: EditKind,
    time: Instant,
    id: u64,
}

/// One open text.
pub struct Document {
    pub rope: Rope,
    pub path: Option<PathBuf>,
    /// Language id in the naming of VS Code (`python`, `rust`, ...).
    pub lang: String,
    pub eol: Eol,
    pub encoding: &'static encoding_rs::Encoding,
    pub bom: bool,
    pub tab_size: usize,
    pub insert_spaces: bool,
    /// Bumped on every change; language servers see it.
    pub version: i64,
    /// First line whose highlighting is stale.
    pub dirty_line: usize,
    pub disk_mtime: Option<SystemTime>,
    /// Number of an untitled document ("Unbenannt-3").
    pub untitled: usize,
    /// Changes since the language server was last told.
    pub lsp_pending: Vec<LspChange>,
    pub lsp_open: bool,
    pub readonly: bool,
    /// Changed on disk while it had unsaved changes.
    pub conflict: bool,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    next_id: u64,
    saved_id: u64,
    /// Breaks the typing group, e.g. after the caret moved.
    seal: bool,
}

pub const UNDO_LIMIT: usize = 2000;

impl Document {
    pub fn empty(untitled: usize) -> Self {
        Self {
            rope: Rope::new(),
            path: None,
            lang: "plaintext".into(),
            eol: Eol::Lf,
            encoding: encoding_rs::UTF_8,
            bom: false,
            tab_size: 4,
            insert_spaces: true,
            version: 1,
            dirty_line: 0,
            disk_mtime: None,
            untitled,
            lsp_pending: Vec::new(),
            lsp_open: false,
            readonly: false,
            conflict: false,
            undo: Vec::new(),
            redo: Vec::new(),
            next_id: 1,
            saved_id: 0,
            seal: false,
        }
    }

    pub fn from_text(text: &str) -> Self {
        let mut d = Self::empty(0);
        d.set_loaded(text);
        d
    }

    /// Replace everything with freshly loaded text (no undo step).
    pub fn set_loaded(&mut self, text: &str) {
        let eol = if text.contains("\r\n") {
            Eol::CrLf
        } else {
            Eol::Lf
        };
        let normalized = if eol == Eol::CrLf {
            text.replace("\r\n", "\n")
        } else {
            text.to_owned()
        };
        self.rope = Rope::from_str(&normalized);
        self.eol = eol;
        self.version += 1;
        self.dirty_line = 0;
        self.undo.clear();
        self.redo.clear();
        self.saved_id = 0;
        self.conflict = false;
        let (spaces, size) = detect_indent(&self.rope);
        if let Some(size) = size {
            self.tab_size = size;
        }
        self.insert_spaces = spaces.unwrap_or(self.insert_spaces);
    }

    /// Read a file, guessing its encoding.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        // A device has no end (/dev/zero fills the memory until the system
        // kills something) and a pipe may never deliver anything.
        if !std::fs::metadata(path)?.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a device or a pipe, not a file with text",
            ));
        }
        let bytes = std::fs::read(path)?;
        let mut d = Self::empty(0);
        let (text, encoding, bom) = decode(&bytes);
        d.encoding = encoding;
        d.bom = bom;
        d.set_loaded(&text);
        d.path = Some(path.to_path_buf());
        d.disk_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        d.readonly = std::fs::metadata(path)
            .map(|m| m.permissions().readonly())
            .unwrap_or(false);
        Ok(d)
    }

    /// The text as saved: line endings and encoding applied.
    pub fn encoded(&self) -> Vec<u8> {
        let mut text = String::with_capacity(self.rope.len_bytes() + 16);
        for chunk in self.rope.chunks() {
            text.push_str(chunk);
        }
        if self.eol == Eol::CrLf {
            text = text.replace('\n', "\r\n");
        }
        encode(&text, self.encoding, self.bom)
    }

    /// Write to `path` through a temporary file, keeping permissions.
    pub fn save_to(&mut self, path: &Path) -> std::io::Result<()> {
        let data = self.encoded();
        write_atomic(path, &data)?;
        self.path = Some(path.to_path_buf());
        self.disk_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        self.mark_saved();
        self.conflict = false;
        Ok(())
    }

    pub fn mark_saved(&mut self) {
        self.saved_id = self.undo.last().map_or(0, |e| e.id);
    }

    pub fn is_dirty(&self) -> bool {
        self.undo.last().map_or(0, |e| e.id) != self.saved_id
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Text of a line without its line break.
    pub fn line(&self, line: usize) -> String {
        if line >= self.rope.len_lines() {
            return String::new();
        }
        let mut s = self.rope.line(line).to_string();
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
        s
    }

    /// Characters of a line without the break.
    pub fn line_len(&self, line: usize) -> usize {
        if line >= self.rope.len_lines() {
            return 0;
        }
        let l = self.rope.line(line);
        let mut n = l.len_chars();
        if n > 0 && l.char(n - 1) == '\n' {
            n -= 1;
        }
        n
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line.min(self.rope.len_lines()))
    }

    pub fn line_end(&self, line: usize) -> usize {
        self.line_start(line) + self.line_len(line)
    }

    pub fn char_to_line(&self, pos: usize) -> usize {
        self.rope.char_to_line(pos.min(self.rope.len_chars()))
    }

    /// Line and column (chars) of an offset.
    pub fn pos_to_lc(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.rope.len_chars());
        let line = self.rope.char_to_line(pos);
        (line, pos - self.rope.line_to_char(line))
    }

    pub fn lc_to_pos(&self, line: usize, col: usize) -> usize {
        if line >= self.rope.len_lines() {
            return self.rope.len_chars();
        }
        self.line_start(line) + col.min(self.line_len(line))
    }

    pub fn char_at(&self, pos: usize) -> Option<char> {
        if pos < self.rope.len_chars() {
            Some(self.rope.char(pos))
        } else {
            None
        }
    }

    pub fn slice(&self, start: usize, end: usize) -> String {
        let n = self.rope.len_chars();
        let (s, e) = (start.min(n), end.min(n));
        if s >= e {
            return String::new();
        }
        self.rope.slice(s..e).to_string()
    }

    /// UTF-16 column of a char column in a line, for language servers.
    pub fn utf16_col(&self, line: usize, col: usize) -> usize {
        if line >= self.rope.len_lines() {
            return 0;
        }
        self.rope
            .line(line)
            .chars()
            .take(col)
            .map(char::len_utf16)
            .sum()
    }

    /// Char column of a UTF-16 column.
    pub fn col_from_utf16(&self, line: usize, col16: usize) -> usize {
        if line >= self.rope.len_lines() {
            return 0;
        }
        let mut units = 0;
        for (i, c) in self.rope.line(line).chars().enumerate() {
            if units >= col16 || c == '\n' {
                return i;
            }
            units += c.len_utf16();
        }
        self.line_len(line)
    }

    /// Apply `changes` (sorted by start, not overlapping) as one undo step.
    pub fn apply(&mut self, changes: Vec<Change>, before: &[Sel], after: &[Sel], kind: EditKind) {
        if changes.is_empty() {
            return;
        }
        let step = self.apply_raw(&changes);
        let now = Instant::now();
        let merge = !self.seal
            && kind != EditKind::Other
            && self.undo.last().is_some_and(|e| {
                e.kind == kind
                    && now.duration_since(e.time).as_millis() < 1500
                    && e.after == before
                    && e.id != self.saved_id
            });
        if merge {
            if let Some(e) = self.undo.last_mut() {
                e.steps.push(step);
                e.after = after.to_vec();
                e.time = now;
            }
        } else {
            let id = self.next_id;
            self.next_id += 1;
            self.undo.push(Entry {
                steps: vec![step],
                before: before.to_vec(),
                after: after.to_vec(),
                kind,
                time: now,
                id,
            });
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.seal = false;
        self.redo.clear();
    }

    /// End the current typing group.
    pub fn seal_undo(&mut self) {
        self.seal = true;
    }

    fn apply_raw(&mut self, changes: &[Change]) -> Step {
        let mut inverse = Vec::with_capacity(changes.len());
        let mut delta: isize = 0;
        for c in changes {
            let removed = self.slice(c.start, c.end);
            let new_start = (c.start as isize + delta) as usize;
            let len = c.text.chars().count();
            inverse.push(Change::new(new_start, new_start + len, removed));
            delta += len as isize - (c.end - c.start) as isize;
        }
        let mut first_line = usize::MAX;
        for c in changes.iter().rev() {
            let n = self.rope.len_chars();
            let (s, e) = (c.start.min(n), c.end.min(n));
            let (sl, sc) = self.pos_to_lc(s);
            let (el, ec) = self.pos_to_lc(e);
            self.lsp_pending.push(LspChange {
                start: (sl, self.utf16_col(sl, sc)),
                end: (el, self.utf16_col(el, ec)),
                text: c.text.clone(),
            });
            first_line = first_line.min(sl);
            if e > s {
                self.rope.remove(s..e);
            }
            if !c.text.is_empty() {
                self.rope.insert(s, &c.text);
            }
        }
        self.dirty_line = self.dirty_line.min(first_line);
        self.version += 1;
        Step {
            inverse,
            forward: changes.to_vec(),
        }
    }

    /// Undo one step; returns the selections to restore.
    pub fn undo(&mut self) -> Option<Vec<Sel>> {
        let entry = self.undo.pop()?;
        for step in entry.steps.iter().rev() {
            self.apply_raw(&step.inverse);
        }
        let sels = entry.before.clone();
        self.redo.push(entry);
        self.seal = true;
        Some(sels)
    }

    pub fn redo(&mut self) -> Option<Vec<Sel>> {
        let entry = self.redo.pop()?;
        for step in &entry.steps {
            self.apply_raw(&step.forward);
        }
        let sels = entry.after.clone();
        self.undo.push(entry);
        self.seal = true;
        Some(sels)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Changes of the last undo entry, for other views to follow along.
    pub fn take_lsp_changes(&mut self) -> Vec<LspChange> {
        std::mem::take(&mut self.lsp_pending)
    }

    /// Replace the whole text by `text` as one undoable step.
    pub fn replace_all(&mut self, text: &str, sels: &[Sel]) {
        let n = self.len_chars();
        self.apply(vec![Change::new(0, n, text)], sels, sels, EditKind::Other);
    }

    /// File name for tabs and titles.
    pub fn name(&self) -> String {
        match &self.path {
            Some(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string()),
            None => orbit_i18n::trf("Unbenannt-{n}", &[("n", &self.untitled)]),
        }
    }

    /// Leading whitespace of a line.
    pub fn indent_of(&self, line: usize) -> String {
        self.line(line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// One level of indentation.
    pub fn indent_unit(&self) -> String {
        if self.insert_spaces {
            " ".repeat(self.tab_size.max(1))
        } else {
            "\t".into()
        }
    }

    /// Visual column of a char column, with tabs expanded.
    pub fn visual_col(&self, line: usize, col: usize) -> usize {
        let mut v = 0;
        if line >= self.rope.len_lines() {
            return 0;
        }
        for c in self.rope.line(line).chars().take(col) {
            if c == '\t' {
                v += self.tab_size - v % self.tab_size.max(1);
            } else if c != '\n' {
                v += crate::text::char_width(c);
            }
        }
        v
    }

    /// Char column nearest to a visual column.
    pub fn col_from_visual(&self, line: usize, vcol: usize) -> usize {
        let mut v = 0;
        let len = self.line_len(line);
        if line >= self.rope.len_lines() {
            return 0;
        }
        for (i, c) in self.rope.line(line).chars().take(len).enumerate() {
            let w = if c == '\t' {
                self.tab_size - v % self.tab_size.max(1)
            } else {
                crate::text::char_width(c)
            };
            if v + w > vcol {
                return if vcol - v > w / 2 { i + 1 } else { i };
            }
            v += w;
        }
        len
    }
}

/// Decode bytes: BOMs, then UTF-8, then Windows-1252.
pub fn decode(bytes: &[u8]) -> (String, &'static encoding_rs::Encoding, bool) {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let (text, _) = enc.decode_without_bom_handling(&bytes[bom_len..]);
        return (text.into_owned(), enc, true);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_owned(), encoding_rs::UTF_8, false),
        Err(_) => {
            let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            (text.into_owned(), encoding_rs::WINDOWS_1252, false)
        }
    }
}

/// Decode with a chosen encoding ("Reopen with Encoding").
pub fn decode_with(bytes: &[u8], enc: &'static encoding_rs::Encoding) -> String {
    let (text, _, _) = enc.decode(bytes);
    text.into_owned()
}

pub fn encode(text: &str, enc: &'static encoding_rs::Encoding, bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if enc == encoding_rs::UTF_16LE {
        if bom {
            out.extend_from_slice(&[0xFF, 0xFE]);
        }
        for u in text.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        return out;
    }
    if enc == encoding_rs::UTF_16BE {
        if bom {
            out.extend_from_slice(&[0xFE, 0xFF]);
        }
        for u in text.encode_utf16() {
            out.extend_from_slice(&u.to_be_bytes());
        }
        return out;
    }
    if enc == encoding_rs::UTF_8 {
        if bom {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        out.extend_from_slice(text.as_bytes());
        return out;
    }
    let (bytes, _, _) = enc.encode(text);
    out.extend_from_slice(&bytes);
    out
}

/// Write through a temporary file next to the target and rename, keeping
/// the permissions of an existing file. Symlinks are written through.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = dir.join(format!(".{name}.mzneo-{}", std::process::id()));
    let perms = std::fs::metadata(&target).map(|m| m.permissions()).ok();
    let result = (|| {
        std::fs::write(&tmp, data)?;
        if let Some(p) = &perms {
            std::fs::set_permissions(&tmp, p.clone())?;
        }
        std::fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        // Directories without write access still allow writing the file.
        return std::fs::write(&target, data);
    }
    result
}

/// Guess indentation: (uses spaces, tab size).
pub fn detect_indent(rope: &Rope) -> (Option<bool>, Option<usize>) {
    let mut tabs = 0usize;
    let mut spaces = 0usize;
    let mut widths = [0usize; 9];
    let mut prev = 0usize;
    for line in rope.lines().take(2000) {
        let mut n: usize = 0;
        let mut first = None;
        for c in line.chars() {
            match c {
                ' ' => n += 1,
                '\t' => {
                    first.get_or_insert('\t');
                    break;
                }
                _ => break,
            }
            first.get_or_insert(' ');
        }
        match first {
            Some('\t') => tabs += 1,
            Some(' ') if n > 0 => {
                spaces += 1;
                let d = n.abs_diff(prev);
                if (2..=8).contains(&d) {
                    widths[d] += 1;
                }
                prev = n;
            }
            _ => {
                if line.chars().any(|c| !c.is_whitespace()) {
                    prev = 0;
                }
            }
        }
    }
    if tabs == 0 && spaces == 0 {
        return (None, None);
    }
    let uses_spaces = spaces >= tabs;
    let size = if uses_spaces {
        widths
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .max_by_key(|(w, c)| (**c, usize::MAX - *w))
            .map(|(w, _)| w)
    } else {
        None
    };
    (Some(uses_spaces), size)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn devices_are_not_loaded_as_text() {
        // /dev/null stands for all of them; /dev/zero would never end.
        assert!(Document::load(Path::new("/dev/null")).is_err());
        assert!(Document::load(Path::new("/dev/zero")).is_err());
    }

    #[test]
    fn edit_undo_redo() {
        let mut d = Document::from_text("hello world");
        let s = [Sel::caret(5)];
        d.apply(
            vec![Change::insert(5, ",")],
            &s,
            &[Sel::caret(6)],
            EditKind::Typing,
        );
        assert_eq!(d.text(), "hello, world");
        assert!(d.is_dirty());
        d.undo();
        assert_eq!(d.text(), "hello world");
        assert!(!d.is_dirty());
        d.redo();
        assert_eq!(d.text(), "hello, world");
    }

    #[test]
    fn multi_change_offsets() {
        let mut d = Document::from_text("a b c");
        d.apply(
            vec![Change::new(0, 1, "xx"), Change::new(4, 5, "yy")],
            &[],
            &[],
            EditKind::Other,
        );
        assert_eq!(d.text(), "xx b yy");
        d.undo();
        assert_eq!(d.text(), "a b c");
    }

    #[test]
    fn crlf_round_trip() {
        let d = Document::from_text("a\r\nb\r\n");
        assert_eq!(d.eol, Eol::CrLf);
        assert_eq!(d.text(), "a\nb\n");
        assert_eq!(d.encoded(), b"a\r\nb\r\n");
    }

    #[test]
    fn indent_detection() {
        let d = Document::from_text("def f():\n  if x:\n    y\n  z\n");
        assert!(d.insert_spaces);
        assert_eq!(d.tab_size, 2);
    }

    #[test]
    fn positions_map_through_edits() {
        let ch = vec![Change::insert(2, "abc")];
        assert_eq!(map_pos(&ch, 1, true), 1);
        assert_eq!(map_pos(&ch, 2, true), 5);
        assert_eq!(map_pos(&ch, 4, true), 7);
    }
}
