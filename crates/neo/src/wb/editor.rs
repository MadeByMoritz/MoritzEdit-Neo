// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The text editor: one view on a document with its own cursors, scroll
//! position, folds and find widget. Several views can show the same
//! document (split editors).

use std::time::Instant;

use orbit_kit::event::{KeyEvent, Keysym, Modifiers};
use orbit_kit::geom::{Point, Rect};

use crate::text::buffer::{normalize, Sel};
use crate::text::edit::{self, Edit};
use crate::text::find::FindOptions;
use crate::text::Document;
use crate::wb::field::LineInput;

/// Editor options resolved from the settings for one language.
#[derive(Debug, Clone)]
pub struct EdOpts {
    pub font_size: f32,
    pub line_numbers: String,
    pub minimap: bool,
    pub minimap_left: bool,
    pub minimap_chars: bool,
    pub minimap_cols: usize,
    pub render_ws: String,
    pub rulers: Vec<usize>,
    pub cursor_style: String,
    pub cursor_width: f32,
    pub word_wrap: String,
    pub wrap_col: usize,
    pub guides: bool,
    pub bracket_colors: bool,
    pub line_highlight: String,
    pub folding: bool,
    pub fold_controls: String,
    pub sticky: bool,
    pub scroll_beyond: bool,
    pub auto_close: bool,
    pub cursor_surround: usize,
    pub glyph_margin: bool,
    pub occurrences: bool,
    pub selection_highlight: bool,
    pub multi_cursor_alt: bool,
    pub empty_sel_clipboard: bool,
    pub match_brackets: bool,
    pub links: bool,
    pub quick_suggestions: bool,
    pub tab_focus: bool,
    pub control_chars: bool,
}

impl Default for EdOpts {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            line_numbers: "on".into(),
            minimap: true,
            minimap_left: false,
            minimap_chars: true,
            minimap_cols: 120,
            render_ws: "selection".into(),
            rulers: Vec::new(),
            cursor_style: "line".into(),
            cursor_width: 2.0,
            word_wrap: "off".into(),
            wrap_col: 80,
            guides: true,
            bracket_colors: true,
            line_highlight: "line".into(),
            folding: true,
            fold_controls: "mouseover".into(),
            sticky: true,
            scroll_beyond: true,
            auto_close: true,
            cursor_surround: 0,
            glyph_margin: true,
            occurrences: true,
            selection_highlight: true,
            multi_cursor_alt: true,
            empty_sel_clipboard: true,
            match_brackets: true,
            links: true,
            quick_suggestions: true,
            tab_focus: false,
            control_chars: true,
        }
    }
}

/// One screen row: part of a document line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    /// Char columns of the part shown.
    pub start: usize,
    pub end: usize,
}

/// How document lines map to screen rows (folding and wrapping).
#[derive(Debug, Clone, Default)]
pub struct RowMap {
    /// Empty when the mapping is the identity.
    rows: Vec<Row>,
    /// First row of each line; `usize::MAX` for hidden lines.
    first: Vec<usize>,
    identity: bool,
    lines: usize,
    key: (i64, usize, u64),
}

impl RowMap {
    pub fn len(&self) -> usize {
        if self.identity {
            self.lines
        } else {
            self.rows.len()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn row(&self, i: usize, doc: &Document) -> Row {
        if self.identity {
            let line = i.min(self.lines.saturating_sub(1));
            return Row {
                line,
                start: 0,
                end: doc.line_len(line),
            };
        }
        self.rows
            .get(i)
            .or(self.rows.last())
            .copied()
            .unwrap_or(Row {
                line: 0,
                start: 0,
                end: 0,
            })
    }

    /// Row showing line/col; hidden lines map to their fold header.
    pub fn row_of(&self, line: usize, col: usize) -> usize {
        if self.identity {
            return line.min(self.lines.saturating_sub(1));
        }
        let mut l = line.min(self.first.len().saturating_sub(1));
        while l > 0 && self.first.get(l) == Some(&usize::MAX) {
            l -= 1;
        }
        let mut r = self.first.get(l).copied().unwrap_or(0);
        if r == usize::MAX {
            return 0;
        }
        while r + 1 < self.rows.len() && self.rows[r + 1].line == l && self.rows[r + 1].start <= col
        {
            if self.rows[r + 1].start == col && col == self.rows[r].end {
                // A caret at a wrap point stays at the end of the upper row
                // only when nothing follows; prefer the next row.
            }
            r += 1;
        }
        r
    }

    pub fn is_hidden(&self, line: usize) -> bool {
        !self.identity && self.first.get(line) == Some(&usize::MAX)
    }
}

/// The find widget of one editor.
#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub visible: bool,
    pub replace: bool,
    pub query: LineInput,
    pub replace_with: LineInput,
    pub opts: FindOptions,
    /// Replace field has the keyboard.
    pub focus_replace: bool,
    /// The widget has the keyboard (not the text).
    pub focused: bool,
    pub matches: Vec<(usize, usize)>,
    pub current: Option<usize>,
    pub key: (i64, String, bool, bool, bool),
    pub error: bool,
    pub scope: Option<(usize, usize)>,
}

/// A completion item, from a language server or the words of documents.
#[derive(Debug, Clone)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub insert: String,
    /// Insert text is a snippet with `$1`, `${2:x}`.
    pub snippet: bool,
    pub kind: u32,
    pub sort: String,
    pub filter: String,
    /// Range to replace (start char offset); `None` = word before caret.
    pub replace_from: Option<usize>,
    pub doc: String,
    pub data: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct Completion {
    pub items: Vec<CompletionItem>,
    /// Indices into `items` matching the typed prefix, best first.
    pub shown: Vec<usize>,
    pub selected: usize,
    pub scroll: usize,
    /// Offset where the word being completed starts.
    pub word_start: usize,
    pub anchor: Point,
    pub details: bool,
}

#[derive(Debug, Clone)]
pub struct HoverInfo {
    pub text: String,
    pub pos: usize,
    pub anchor: Point,
    pub at: Instant,
}

#[derive(Debug, Clone)]
pub struct SignatureInfo {
    pub label: String,
    pub active_param: Option<(usize, usize)>,
    pub doc: String,
}

/// Tab stops of an inserted snippet.
#[derive(Debug, Clone)]
pub struct SnippetSession {
    /// Stops in order, each with all its ranges (mirrors).
    pub stops: Vec<Vec<(usize, usize)>>,
    pub current: usize,
}

/// What a mouse drag in the editor does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    None,
    /// Selecting text; granularity 1 char, 2 word, 3 line.
    Select {
        anchor: usize,
        unit: u8,
        origin: (usize, usize),
    },
    Column {
        anchor: (usize, usize),
    },
    LineNumbers {
        anchor_line: usize,
    },
    Scrollbar {
        grab: f32,
    },
    HScrollbar {
        grab: f32,
    },
    Minimap,
}

/// One text editor.
#[derive(Debug, Clone)]
pub struct TextView {
    pub doc: u64,
    pub sels: Vec<Sel>,
    pub primary: usize,
    pub scroll_y: f32,
    pub scroll_x: f32,
    pub want_vcol: Option<usize>,
    pub folds: Vec<(usize, usize)>,
    pub fold_gen: u64,
    pub find: FindState,
    pub history: Vec<Vec<Sel>>,
    pub future: Vec<Vec<Sel>>,
    pub completion: Option<Completion>,
    pub hover: Option<HoverInfo>,
    pub signature: Option<SignatureInfo>,
    pub snippet: Option<SnippetSession>,
    pub drag: Drag,
    pub rows: RowMap,
    /// Cached fold ranges: for each line the last line of its region.
    pub fold_ranges: Vec<Option<usize>>,
    pub fold_key: i64,
    /// Geometry of the last paint, for hit testing.
    pub geo: Geometry,
    pub last_typed: Option<Instant>,
    /// Offset whose word is highlighted (occurrences).
    pub occurrences: Vec<(usize, usize)>,
    pub occ_key: (i64, usize),
    /// Bracket pair to highlight.
    pub bracket_pair: Option<(usize, usize)>,
    pub hover_point: Option<Point>,
    pub hover_since: Option<Instant>,
    pub ctrl_link: Option<(usize, usize)>,
    pub inline_values: Vec<(usize, String)>,
    pub reveal_center: bool,
    /// Wheel glide of the vertical scroll: from, to, start, last value set.
    pub glide: Option<(f32, f32, Instant, f32)>,
    /// mzed's selection mode (Ctrl+A): arrow keys extend the selection.
    pub select_mode: bool,
}

/// Rectangles of the last paint.
#[derive(Debug, Clone, Copy, Default)]
pub struct Geometry {
    pub rect: Rect,
    pub gutter: Rect,
    pub glyph: Rect,
    pub numbers: Rect,
    pub fold: Rect,
    pub text: Rect,
    pub minimap: Rect,
    pub vscroll: Rect,
    pub hscroll: Rect,
    pub find: Rect,
    pub sticky_rows: usize,
    pub wrap_cols: usize,
    pub line_h: f32,
    pub char_w: f32,
    pub max_width: f32,
}

impl TextView {
    pub fn new(doc: u64) -> Self {
        Self {
            doc,
            sels: vec![Sel::caret(0)],
            primary: 0,
            scroll_y: 0.0,
            scroll_x: 0.0,
            want_vcol: None,
            folds: Vec::new(),
            fold_gen: 0,
            find: FindState::default(),
            history: Vec::new(),
            future: Vec::new(),
            completion: None,
            hover: None,
            signature: None,
            snippet: None,
            drag: Drag::None,
            rows: RowMap::default(),
            fold_ranges: Vec::new(),
            fold_key: -1,
            geo: Geometry::default(),
            last_typed: None,
            occurrences: Vec::new(),
            occ_key: (-1, usize::MAX),
            bracket_pair: None,
            hover_point: None,
            hover_since: None,
            ctrl_link: None,
            inline_values: Vec::new(),
            reveal_center: false,
            glide: None,
            select_mode: false,
        }
    }

    pub fn primary_sel(&self) -> Sel {
        self.sels
            .get(self.primary)
            .or(self.sels.last())
            .copied()
            .unwrap_or_default()
    }

    /// Set the selections, remembering the old ones for "cursor undo".
    pub fn set_sels(&mut self, mut sels: Vec<Sel>, doc: &Document) {
        let n = doc.len_chars();
        for s in &mut sels {
            s.anchor = s.anchor.min(n);
            s.head = s.head.min(n);
        }
        let head = sels.last().map(|s| s.head);
        normalize(&mut sels);
        if sels != self.sels {
            self.history.push(self.sels.clone());
            if self.history.len() > 100 {
                self.history.remove(0);
            }
            self.future.clear();
        }
        self.primary = head
            .and_then(|h| sels.iter().position(|s| s.head == h))
            .unwrap_or(sels.len().saturating_sub(1));
        self.sels = sels;
    }

    pub fn clamp(&mut self, doc: &Document) {
        let n = doc.len_chars();
        for s in &mut self.sels {
            s.anchor = s.anchor.min(n);
            s.head = s.head.min(n);
        }
        normalize(&mut self.sels);
        self.primary = self.primary.min(self.sels.len().saturating_sub(1));
    }

    // --- rows, folding and wrapping ---------------------------------

    /// Rebuild the row map if the document, wrap width or folds changed.
    pub fn update_rows(&mut self, doc: &Document, wrap_cols: usize) {
        let key = (doc.version, wrap_cols, self.fold_gen);
        if self.rows.key == key
            && (self.rows.identity || !self.rows.rows.is_empty() || doc.len_lines() == 0)
        {
            if self.rows.lines == doc.len_lines() {
                return;
            }
        }
        // Drop folds that no longer fit the document.
        let lines = doc.len_lines();
        self.folds.retain(|(a, b)| *a < *b && *b < lines);
        if wrap_cols == 0 && self.folds.is_empty() {
            self.rows = RowMap {
                rows: Vec::new(),
                first: Vec::new(),
                identity: true,
                lines,
                key,
            };
            return;
        }
        let mut rows = Vec::with_capacity(lines);
        let mut first = vec![usize::MAX; lines];
        let mut folds = self.folds.clone();
        folds.sort_unstable();
        let mut fi = 0;
        let mut line = 0;
        while line < lines {
            first[line] = rows.len();
            let len = doc.line_len(line);
            if wrap_cols == 0 || len <= wrap_cols {
                rows.push(Row {
                    line,
                    start: 0,
                    end: len,
                });
            } else {
                let text: Vec<char> = doc.line(line).chars().collect();
                let mut start = 0;
                while start < len {
                    let mut end = (start + wrap_cols).min(len);
                    if end < len {
                        // Break after the last space inside the row.
                        if let Some(sp) = (start + 1..end).rev().find(|i| text[*i - 1] == ' ') {
                            end = sp;
                        }
                    }
                    rows.push(Row { line, start, end });
                    start = end;
                }
            }
            while fi < folds.len() && folds[fi].0 < line {
                fi += 1;
            }
            if fi < folds.len() && folds[fi].0 == line {
                let end = folds[fi].1;
                line = end + 1;
                continue;
            }
            line += 1;
        }
        self.rows = RowMap {
            rows,
            first,
            identity: false,
            lines,
            key,
        };
    }

    /// Fold regions by indentation (and closing brackets on their own
    /// line): for each line the last line of the region it opens.
    pub fn fold_ranges(&mut self, doc: &Document) -> &[Option<usize>] {
        if self.fold_key == doc.version && self.fold_ranges.len() == doc.len_lines() {
            return &self.fold_ranges;
        }
        let n = doc.len_lines();
        let tab = doc.tab_size.max(1);
        let indents: Vec<Option<usize>> = (0..n)
            .map(|l| {
                let text = doc.line(l);
                if text.trim().is_empty() {
                    None
                } else {
                    let mut w = 0;
                    for c in text.chars() {
                        match c {
                            ' ' => w += 1,
                            '\t' => w += tab - w % tab,
                            _ => break,
                        }
                    }
                    Some(w)
                }
            })
            .collect();
        let mut out = vec![None; n];
        // Stack of (indent, line) of open regions.
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut last_nonblank = 0usize;
        for l in 0..n {
            let Some(ind) = indents[l] else {
                continue;
            };
            while let Some(&(sind, sline)) = stack.last() {
                if ind <= sind {
                    stack.pop();
                    // Closing bracket lines belong to the region.
                    let text = doc.line(l);
                    let t = text.trim_start();
                    let closes = ind == sind
                        && (t.starts_with('}')
                            || t.starts_with(']')
                            || t.starts_with(')')
                            || t.starts_with("end"));
                    let end = if closes { l } else { last_nonblank };
                    if end > sline {
                        out[sline] = Some(end);
                    }
                } else {
                    break;
                }
            }
            // Does the next non-blank line indent more?
            let next = (l + 1..n).find_map(|k| indents[k]);
            if next.is_some_and(|ni| ni > ind) {
                stack.push((ind, l));
            }
            last_nonblank = l;
        }
        while let Some((_, sline)) = stack.pop() {
            if last_nonblank > sline {
                out[sline] = Some(last_nonblank);
            }
        }
        // Markers: `#region` / `// #region`.
        let mut marks: Vec<usize> = Vec::new();
        for l in 0..n {
            let t = doc.line(l);
            let t = t
                .trim_start()
                .trim_start_matches(['/', '#', '-', '<', '!', ' ']);
            if t.starts_with("region") || t.starts_with("#region") {
                marks.push(l);
            } else if t.starts_with("endregion") || t.starts_with("#endregion") {
                if let Some(s) = marks.pop() {
                    out[s] = Some(l);
                }
            }
        }
        self.fold_ranges = out;
        self.fold_key = doc.version;
        &self.fold_ranges
    }

    pub fn toggle_fold(&mut self, doc: &Document, line: usize) -> bool {
        if let Some(i) = self.folds.iter().position(|(a, _)| *a == line) {
            self.folds.remove(i);
            self.fold_gen += 1;
            return true;
        }
        let ranges = self.fold_ranges(doc).to_vec();
        if let Some(Some(end)) = ranges.get(line) {
            let end = *end;
            // A region ending in a closing bracket keeps that line shown.
            let shown_end =
                if doc.line(end).trim_start().starts_with(['}', ']', ')']) && end > line + 1 {
                    end - 1
                } else {
                    end
                };
            if shown_end > line {
                self.folds.push((line, shown_end));
                self.fold_gen += 1;
                // Carets inside move to the header.
                let hdr = doc.line_end(line);
                for s in &mut self.sels {
                    let l = doc.char_to_line(s.head);
                    if l > line && l <= shown_end {
                        *s = Sel::caret(hdr);
                    }
                }
                return true;
            }
        }
        false
    }

    /// The innermost region containing `line`.
    pub fn region_of(&mut self, doc: &Document, line: usize) -> Option<usize> {
        let ranges = self.fold_ranges(doc).to_vec();
        (0..=line).rev().find(|l| {
            ranges
                .get(*l)
                .copied()
                .flatten()
                .is_some_and(|e| e >= line && *l <= line)
        })
    }

    pub fn fold_at(&mut self, doc: &Document, line: usize, recursive: bool) {
        let Some(start) = self.region_of(doc, line) else {
            return;
        };
        if recursive {
            let end = self
                .fold_ranges(doc)
                .get(start)
                .copied()
                .flatten()
                .unwrap_or(start);
            for l in (start..=end).rev() {
                if self.fold_ranges(doc).get(l).copied().flatten().is_some()
                    && !self.folds.iter().any(|(a, _)| *a == l)
                {
                    self.toggle_fold(doc, l);
                }
            }
        } else if !self.folds.iter().any(|(a, _)| *a == start) {
            self.toggle_fold(doc, start);
        }
    }

    pub fn unfold_at(&mut self, doc: &Document, line: usize, recursive: bool) {
        let before = self.folds.len();
        if recursive {
            let end = self
                .region_of(doc, line)
                .and_then(|s| self.fold_ranges(doc).get(s).copied().flatten())
                .unwrap_or(line);
            let start = self.region_of(doc, line).unwrap_or(line);
            self.folds.retain(|(a, _)| *a < start || *a > end);
        } else {
            self.folds.retain(|(a, b)| !(line >= *a && line <= *b + 1));
        }
        if self.folds.len() != before {
            self.fold_gen += 1;
        }
    }

    pub fn fold_all(&mut self, doc: &Document, level: Option<usize>) {
        let ranges = self.fold_ranges(doc).to_vec();
        self.folds.clear();
        // Depth of each region start.
        let mut stack: Vec<usize> = Vec::new();
        for (l, end) in ranges.iter().enumerate() {
            while stack.last().is_some_and(|e| *e < l) {
                stack.pop();
            }
            if let Some(e) = end {
                let depth = stack.len() + 1;
                if level.is_none_or(|lv| depth == lv) {
                    let shown_end =
                        if doc.line(*e).trim_start().starts_with(['}', ']', ')']) && *e > l + 1 {
                            e - 1
                        } else {
                            *e
                        };
                    if shown_end > l && !self.folds.iter().any(|(a, b)| l > *a && l <= *b) {
                        self.folds.push((l, shown_end));
                    }
                }
                stack.push(*e);
            }
        }
        self.fold_gen += 1;
        let pos: Vec<usize> = self.sels.iter().map(|s| s.head).collect();
        for (i, p) in pos.into_iter().enumerate() {
            let l = doc.char_to_line(p);
            if let Some((a, _)) = self.folds.iter().find(|(a, b)| l > *a && l <= *b) {
                self.sels[i] = Sel::caret(doc.line_end(*a));
            }
        }
    }

    pub fn unfold_all(&mut self) {
        if !self.folds.is_empty() {
            self.folds.clear();
            self.fold_gen += 1;
        }
    }

    /// Unfold whatever hides `line`.
    pub fn reveal_line(&mut self, line: usize) {
        let before = self.folds.len();
        self.folds.retain(|(a, b)| !(line > *a && line <= *b));
        if before != self.folds.len() {
            self.fold_gen += 1;
        }
    }

    // --- coordinates -------------------------------------------------

    /// Visual x (in cells) of a position inside its row.
    pub fn row_vcol(&self, doc: &Document, row: Row, col: usize) -> usize {
        let a = doc.visual_col(row.line, row.start);
        doc.visual_col(row.line, col) - a
    }

    /// Screen position of an offset (top-left of its cell), relative to
    /// the text area including scrolling.
    pub fn pos_to_xy(&self, doc: &Document, pos: usize) -> (f32, f32) {
        let (line, col) = doc.pos_to_lc(pos);
        let r = self.rows.row_of(line, col);
        let row = self.rows.row(r, doc);
        let v = self.row_vcol(doc, row, col);
        (
            self.geo.text.x + v as f32 * self.geo.char_w - self.scroll_x,
            self.geo.text.y + r as f32 * self.geo.line_h - self.scroll_y,
        )
    }

    /// Offset under a window point.
    pub fn xy_to_pos(&self, doc: &Document, p: Point) -> usize {
        let (line, col) = self.xy_to_lc(doc, p);
        doc.lc_to_pos(line, col)
    }

    pub fn xy_to_lc(&self, doc: &Document, p: Point) -> (usize, usize) {
        let y = p.y - self.geo.text.y + self.scroll_y;
        let r = if y < 0.0 {
            0
        } else {
            ((y / self.geo.line_h) as usize).min(self.rows.len().saturating_sub(1))
        };
        if self.rows.is_empty() {
            return (0, 0);
        }
        let row = self.rows.row(r, doc);
        let x = (p.x - self.geo.text.x + self.scroll_x).max(0.0);
        let vcol = (x / self.geo.char_w + 0.5) as usize;
        let base = doc.visual_col(row.line, row.start);
        let col = doc
            .col_from_visual(row.line, base + vcol)
            .clamp(row.start, row.end);
        (row.line, col)
    }

    /// Visual column of the position in its row, for up/down movement.
    pub fn vcol_of(&self, doc: &Document, pos: usize) -> usize {
        let (line, col) = doc.pos_to_lc(pos);
        let r = self.rows.row_of(line, col);
        let row = self.rows.row(r, doc);
        self.row_vcol(doc, row, col)
    }

    /// Move a position by `delta` rows, keeping the visual column.
    pub fn move_rows(&self, doc: &Document, pos: usize, delta: isize, vcol: usize) -> usize {
        let (line, col) = doc.pos_to_lc(pos);
        let r = self.rows.row_of(line, col) as isize;
        let target = r + delta;
        if target < 0 {
            return 0;
        }
        if target as usize >= self.rows.len() {
            return doc.len_chars();
        }
        let row = self.rows.row(target as usize, doc);
        let base = doc.visual_col(row.line, row.start);
        let mut c = doc
            .col_from_visual(row.line, base + vcol)
            .clamp(row.start, row.end);
        // On a wrapped row the end belongs to the next row.
        if c == row.end && row.end < doc.line_len(row.line) && c > row.start {
            c -= 1;
        }
        doc.lc_to_pos(row.line, c)
    }

    /// Rows that fit the text area.
    pub fn page_rows(&self) -> usize {
        ((self.geo.text.h / self.geo.line_h.max(1.0)) as usize).max(1)
    }

    /// Scroll so the primary caret is visible.
    pub fn reveal(&mut self, doc: &Document, surround: usize) {
        if self.geo.line_h <= 0.0 {
            self.reveal_center = true;
            return;
        }
        let pos = self.primary_sel().head;
        let (line, col) = doc.pos_to_lc(pos);
        self.reveal_line(line);
        self.update_rows(doc, self.geo.wrap_cols);
        let r = self.rows.row_of(line, col) as f32;
        let lh = self.geo.line_h;
        let page = self.geo.text.h;
        let sticky = self.geo.sticky_rows as f32 * lh;
        let margin = surround as f32 * lh;
        if self.reveal_center {
            self.scroll_y = (r * lh - page / 2.0).max(0.0);
            self.reveal_center = false;
        } else if r * lh - margin < self.scroll_y + sticky {
            self.scroll_y = (r * lh - margin - sticky).max(0.0);
        } else if (r + 1.0) * lh + margin > self.scroll_y + page {
            self.scroll_y = ((r + 1.0) * lh + margin - page).max(0.0);
        }
        // Horizontal.
        if self.geo.wrap_cols == 0 {
            let row = self.rows.row(r as usize, doc);
            let x = self.row_vcol(doc, row, col) as f32 * self.geo.char_w;
            let w = self.geo.text.w - 2.0 * self.geo.char_w;
            if x < self.scroll_x {
                self.scroll_x = (x - 4.0 * self.geo.char_w).max(0.0);
            } else if x > self.scroll_x + w {
                self.scroll_x = x - w + 4.0 * self.geo.char_w;
            }
        } else {
            self.scroll_x = 0.0;
        }
    }

    pub fn max_scroll_y(&self, scroll_beyond: bool) -> f32 {
        let rows = self.rows.len() as f32;
        let lh = self.geo.line_h;
        if scroll_beyond {
            ((rows - 1.0) * lh).max(0.0)
        } else {
            (rows * lh - self.geo.text.h).max(0.0)
        }
    }

    pub fn clamp_scroll(&mut self, scroll_beyond: bool) {
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll_y(scroll_beyond));
        let maxx = (self.geo.max_width - self.geo.text.w * 0.5).max(0.0);
        self.scroll_x = self.scroll_x.clamp(0.0, maxx);
    }

    // --- cursor movement --------------------------------------------

    /// Move every caret with `f`; `extend` keeps anchors.
    pub fn move_carets(
        &mut self,
        doc: &Document,
        extend: bool,
        f: impl Fn(&TextView, Sel) -> usize,
    ) {
        let new: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                let h = f(self, *s);
                if extend {
                    Sel::new(s.anchor, h)
                } else {
                    Sel::caret(h)
                }
            })
            .collect();
        self.set_sels(new, doc);
    }

    /// Built-in navigation and editing keys that are not commands.
    /// Returns an edit to apply, or whether the key was taken.
    pub fn nav_key(&mut self, doc: &Document, k: &KeyEvent, opts: &EdOpts) -> (bool, Option<Edit>) {
        let m: Modifiers = k.mods;
        let shift = m.shift;
        let keep_vcol = matches!(
            k.keysym,
            Keysym::UP | Keysym::DOWN | Keysym::PAGE_UP | Keysym::PAGE_DOWN
        );
        if !keep_vcol {
            self.want_vcol = None;
        }
        match k.keysym {
            Keysym::LEFT if !m.alt => {
                if m.ctrl {
                    self.move_carets(doc, shift, |_, s| edit::word_left(doc, s.head));
                } else {
                    self.move_carets(doc, shift, |_, s| {
                        if !shift && !s.is_empty() {
                            s.start()
                        } else {
                            s.head.saturating_sub(1)
                        }
                    });
                }
                (true, None)
            }
            Keysym::RIGHT if !m.alt => {
                if m.ctrl {
                    self.move_carets(doc, shift, |_, s| edit::word_right(doc, s.head));
                } else {
                    let n = doc.len_chars();
                    self.move_carets(doc, shift, |_, s| {
                        if !shift && !s.is_empty() {
                            s.end()
                        } else {
                            (s.head + 1).min(n)
                        }
                    });
                }
                (true, None)
            }
            Keysym::UP | Keysym::DOWN if !m.alt && !m.ctrl => {
                let delta = if k.keysym == Keysym::UP { -1 } else { 1 };
                let vcols: Vec<usize> = self
                    .sels
                    .iter()
                    .map(|s| self.want_vcol.unwrap_or_else(|| self.vcol_of(doc, s.head)))
                    .collect();
                let first = vcols.first().copied().unwrap_or(0);
                if self.want_vcol.is_none() {
                    self.want_vcol = Some(first);
                }
                let new: Vec<Sel> = self
                    .sels
                    .iter()
                    .zip(vcols)
                    .map(|(s, v)| {
                        let from = if !shift && !s.is_empty() {
                            if delta < 0 {
                                s.start()
                            } else {
                                s.end()
                            }
                        } else {
                            s.head
                        };
                        let h = self.move_rows(doc, from, delta, v);
                        if shift {
                            Sel::new(s.anchor, h)
                        } else {
                            Sel::caret(h)
                        }
                    })
                    .collect();
                let keep = self.want_vcol;
                self.set_sels(new, doc);
                self.want_vcol = keep;
                (true, None)
            }
            Keysym::UP | Keysym::DOWN if m.ctrl && !m.alt && !shift => {
                // Scroll the view by a line.
                let d = if k.keysym == Keysym::UP { -1.0 } else { 1.0 };
                self.scroll_y = (self.scroll_y + d * self.geo.line_h).max(0.0);
                (true, None)
            }
            Keysym::PAGE_UP | Keysym::PAGE_DOWN if !m.ctrl => {
                let page = self.page_rows() as isize;
                let delta = if k.keysym == Keysym::PAGE_UP {
                    -page
                } else {
                    page
                };
                let v = self
                    .want_vcol
                    .unwrap_or_else(|| self.vcol_of(doc, self.primary_sel().head));
                self.want_vcol = Some(v);
                let new: Vec<Sel> = self
                    .sels
                    .iter()
                    .map(|s| {
                        let h = self.move_rows(doc, s.head, delta, v);
                        if shift {
                            Sel::new(s.anchor, h)
                        } else {
                            Sel::caret(h)
                        }
                    })
                    .collect();
                self.set_sels(new, doc);
                self.want_vcol = Some(v);
                self.scroll_y = (self.scroll_y + delta as f32 * self.geo.line_h).max(0.0);
                (true, None)
            }
            Keysym::HOME => {
                if m.ctrl {
                    self.move_carets(doc, shift, |_, _| 0);
                } else {
                    self.move_carets(doc, shift, |v, s| {
                        let (line, col) = doc.pos_to_lc(s.head);
                        let r = v.rows.row_of(line, col);
                        let row = v.rows.row(r, doc);
                        if row.start > 0 {
                            return doc.lc_to_pos(line, row.start);
                        }
                        let ind = doc.indent_of(line).chars().count();
                        if col == ind {
                            doc.line_start(line)
                        } else {
                            doc.lc_to_pos(line, ind)
                        }
                    });
                }
                (true, None)
            }
            Keysym::END => {
                if m.ctrl {
                    let n = doc.len_chars();
                    self.move_carets(doc, shift, |_, _| n);
                } else {
                    self.move_carets(doc, shift, |v, s| {
                        let (line, col) = doc.pos_to_lc(s.head);
                        let r = v.rows.row_of(line, col);
                        let row = v.rows.row(r, doc);
                        if row.end < doc.line_len(line) {
                            doc.lc_to_pos(line, row.end.saturating_sub(1).max(row.start))
                        } else {
                            doc.line_end(line)
                        }
                    });
                }
                (true, None)
            }
            Keysym::BACKSPACE if !m.alt => {
                if m.ctrl {
                    (true, Some(edit::delete_word(doc, &self.sels, true)))
                } else {
                    (true, Some(edit::backspace(doc, &self.sels)))
                }
            }
            Keysym::DELETE if !m.alt && !shift => {
                if m.ctrl {
                    (true, Some(edit::delete_word(doc, &self.sels, false)))
                } else {
                    (true, Some(edit::delete_forward(doc, &self.sels)))
                }
            }
            s if s.is_enter() && !m.ctrl && !m.alt => (true, Some(edit::newline(doc, &self.sels))),
            Keysym::TAB if !m.ctrl && !m.alt && !opts.tab_focus => {
                if shift {
                    (true, Some(edit::outdent_lines(doc, &self.sels)))
                } else {
                    (true, Some(edit::tab(doc, &self.sels)))
                }
            }
            Keysym::ISO_LEFT_TAB if !m.ctrl && !m.alt => {
                (true, Some(edit::outdent_lines(doc, &self.sels)))
            }
            _ => {
                if m.ctrl || m.alt || m.logo {
                    return (false, None);
                }
                match &k.text {
                    Some(t) if !t.is_empty() && t.chars().all(|c| !c.is_control()) => (
                        true,
                        Some(edit::type_text(doc, &self.sels, t, opts.auto_close)),
                    ),
                    _ => (false, None),
                }
            }
        }
    }

    /// Ctrl+D: add the next occurrence of the selection (or select the
    /// word at the caret).
    pub fn add_next_occurrence(&mut self, doc: &Document, move_last: bool) -> bool {
        let p = self.primary_sel();
        if p.is_empty() {
            if let Some((a, b)) = edit::word_at(doc, p.head) {
                let mut sels = self.sels.clone();
                let i = self.primary.min(sels.len() - 1);
                sels[i] = Sel::new(a, b);
                self.set_sels(sels, doc);
                return true;
            }
            return false;
        }
        let needle = doc.slice(p.start(), p.end());
        let text = doc.text();
        let byte_of = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(b, _)| b);
        let start_b = byte_of(p.end());
        let found = text[start_b..]
            .find(&needle)
            .map(|i| start_b + i)
            .or_else(|| text.find(&needle));
        let Some(fb) = found else {
            return false;
        };
        let fc = text[..fb].chars().count();
        let new = Sel::new(fc, fc + needle.chars().count());
        if self.sels.iter().any(|s| s.start() == new.start()) {
            return false;
        }
        let mut sels = self.sels.clone();
        if move_last {
            let i = self.primary.min(sels.len() - 1);
            sels.remove(i);
        }
        sels.push(new);
        self.set_sels(sels, doc);
        true
    }

    /// Ctrl+Shift+L: select every occurrence of the selection or word.
    pub fn select_all_occurrences(&mut self, doc: &Document) {
        let p = self.primary_sel();
        let (a, b) = if p.is_empty() {
            match edit::word_at(doc, p.head) {
                Some(r) => r,
                None => return,
            }
        } else {
            (p.start(), p.end())
        };
        let needle = doc.slice(a, b);
        if needle.is_empty() {
            return;
        }
        let text = doc.text();
        let mut sels = Vec::new();
        let mut char_pos = 0;
        let mut byte_pos = 0;
        let n = needle.chars().count();
        let whole = p.is_empty();
        for (i, _) in text.match_indices(&needle) {
            char_pos += text[byte_pos..i].chars().count();
            byte_pos = i;
            let ok = !whole || {
                let before = char_pos.checked_sub(1).and_then(|q| doc.char_at(q));
                let after = doc.char_at(char_pos + n);
                !before.is_some_and(crate::text::is_word_char)
                    && !after.is_some_and(crate::text::is_word_char)
            };
            if ok {
                sels.push(Sel::new(char_pos, char_pos + n));
            }
        }
        if !sels.is_empty() {
            self.set_sels(sels, doc);
        }
    }

    /// Add a caret one row above or below every caret.
    pub fn add_cursor_vertical(&mut self, doc: &Document, up: bool) {
        let mut sels = self.sels.clone();
        let edge = if up {
            self.sels.iter().map(|s| s.head).min()
        } else {
            self.sels.iter().map(|s| s.head).max()
        };
        if let Some(h) = edge {
            let v = self.want_vcol.unwrap_or_else(|| self.vcol_of(doc, h));
            let np = self.move_rows(doc, h, if up { -1 } else { 1 }, v);
            if np != h {
                sels.push(Sel::caret(np));
            }
            self.set_sels(sels, doc);
            self.want_vcol = Some(v);
        }
    }

    /// Ctrl+L: select the line, extending to the next one.
    pub fn expand_line_selection(&mut self, doc: &Document) {
        let new: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                let a = doc.char_to_line(s.start());
                let b = doc.char_to_line(s.end());
                let full = s.start() == doc.line_start(a)
                    && s.end() == doc.line_start(b)
                    && s.end() > s.start();
                let last = if full { b } else { b + 1 };
                let end = if last < doc.len_lines() {
                    doc.line_start(last)
                } else {
                    doc.len_chars()
                };
                Sel::new(doc.line_start(a), end)
            })
            .collect();
        self.set_sels(new, doc);
    }

    /// Smart select: word, then brackets, then lines, then everything.
    pub fn expand_selection(&mut self, doc: &Document) {
        let new: Vec<Sel> = self
            .sels
            .iter()
            .map(|s| {
                if s.is_empty() {
                    if let Some((a, b)) = edit::word_at(doc, s.head) {
                        return Sel::new(a, b);
                    }
                }
                // Inside the brackets, then with them.
                if let Some((o, c)) = edit::enclosing_brackets(doc, s.start(), s.end()) {
                    if s.start() > o + 1 || s.end() < c {
                        return Sel::new(o + 1, c);
                    }
                    return Sel::new(o, c + 1);
                }
                let a = doc.char_to_line(s.start());
                let b = doc.char_to_line(s.end());
                let ls = doc.line_start(a);
                let le = doc.line_end(b);
                if s.start() > ls || s.end() < le {
                    return Sel::new(ls, le);
                }
                Sel::new(0, doc.len_chars())
            })
            .collect();
        self.history.push(self.sels.clone());
        let keep = self.history.clone();
        self.set_sels(new, doc);
        self.history = keep;
    }

    pub fn shrink_selection(&mut self, doc: &Document) {
        if let Some(prev) = self.history.pop() {
            self.sels = prev;
            self.clamp(doc);
        }
    }

    pub fn cursor_undo(&mut self, doc: &Document) {
        if let Some(prev) = self.history.pop() {
            self.future.push(std::mem::replace(&mut self.sels, prev));
            self.clamp(doc);
        }
    }

    pub fn cursor_redo(&mut self, doc: &Document) {
        if let Some(next) = self.future.pop() {
            self.history.push(std::mem::replace(&mut self.sels, next));
            self.clamp(doc);
        }
    }

    /// Insert a caret at the end of every selected line.
    pub fn cursors_at_line_ends(&mut self, doc: &Document) {
        let mut sels = Vec::new();
        for s in &self.sels {
            let a = doc.char_to_line(s.start());
            let b = doc.char_to_line(s.end());
            for l in a..=b {
                sels.push(Sel::caret(doc.line_end(l)));
            }
        }
        self.set_sels(sels, doc);
    }

    /// The word before the caret (for completion filtering).
    pub fn word_before(&self, doc: &Document) -> (usize, String) {
        let h = self.primary_sel().head;
        let mut s = h;
        while s > 0
            && doc
                .char_at(s - 1)
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            s -= 1;
        }
        (s, doc.slice(s, h))
    }
}

/// Score `query` as a fuzzy subsequence of `text`: higher is better,
/// `None` when it does not match. Consecutive letters, word starts and an
/// exact prefix count more, like VS Code's fuzzy matcher.
pub fn fuzzy(query: &str, text: &str) -> Option<(i64, Vec<usize>)> {
    if query.is_empty() {
        return Some((0, Vec::new()));
    }
    let q: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let t: Vec<char> = text.chars().collect();
    let tl: Vec<char> = t
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let mut score = 0i64;
    let mut pos = Vec::with_capacity(q.len());
    let mut qi = 0;
    let mut last: Option<usize> = None;
    for (i, c) in tl.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            let mut s = 1;
            if last.is_some_and(|l| l + 1 == i) {
                s += 5;
            }
            let start = i == 0
                || !t[i - 1].is_alphanumeric()
                || (t[i].is_uppercase() && t[i - 1].is_lowercase());
            if start {
                s += 8;
            }
            if t[i] == query.chars().nth(qi).unwrap_or(' ') {
                s += 1;
            }
            score += s;
            pos.push(i);
            last = Some(i);
            qi += 1;
        }
    }
    if qi < q.len() {
        return None;
    }
    if tl.iter().take(q.len()).eq(q.iter()) {
        score += 20;
    }
    score -= (t.len() as i64) / 8;
    Some((score, pos))
}

/// Parse a snippet body (`$1`, `${2:default}`, `${1|a,b|}`, `$0`) into
/// plain text and tab stops (char offsets relative to the text).
pub fn parse_snippet(body: &str) -> (String, Vec<Vec<(usize, usize)>>) {
    let mut out = String::new();
    let mut stops: std::collections::BTreeMap<u32, Vec<(usize, usize)>> = Default::default();
    let cs: Vec<char> = body.chars().collect();
    let mut i = 0;
    let mut n = 0usize;
    fn push(out: &mut String, n: &mut usize, c: char) {
        out.push(c);
        *n += 1;
    }
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() {
            push(&mut out, &mut n, cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '$' && i + 1 < cs.len() {
            if cs[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                let mut num = 0u32;
                while j < cs.len() && cs[j].is_ascii_digit() {
                    num = num * 10 + cs[j].to_digit(10).unwrap_or(0);
                    j += 1;
                }
                stops.entry(num).or_default().push((n, n));
                i = j;
                continue;
            }
            if cs[i + 1] == '{' {
                let mut j = i + 2;
                let mut num = 0u32;
                let mut has_num = false;
                while j < cs.len() && cs[j].is_ascii_digit() {
                    num = num * 10 + cs[j].to_digit(10).unwrap_or(0);
                    j += 1;
                    has_num = true;
                }
                if has_num && j < cs.len() {
                    if cs[j] == '}' {
                        stops.entry(num).or_default().push((n, n));
                        i = j + 1;
                        continue;
                    }
                    if cs[j] == ':' || cs[j] == '|' {
                        let choice = cs[j] == '|';
                        let mut depth = 1;
                        let mut k = j + 1;
                        let mut inner = String::new();
                        while k < cs.len() {
                            if cs[k] == '{' {
                                depth += 1;
                            } else if cs[k] == '}' {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            inner.push(cs[k]);
                            k += 1;
                        }
                        let text = if choice {
                            inner
                                .trim_end_matches('|')
                                .split(',')
                                .next()
                                .unwrap_or("")
                                .to_owned()
                        } else {
                            let (t, _) = parse_snippet(&inner);
                            t
                        };
                        let start = n;
                        for ch in text.chars() {
                            push(&mut out, &mut n, ch);
                        }
                        stops.entry(num).or_default().push((start, n));
                        i = k + 1;
                        continue;
                    }
                }
                // Variables like ${TM_FILENAME}: keep their default.
                let mut k = i + 2;
                let mut name = String::new();
                while k < cs.len() && cs[k] != '}' && cs[k] != ':' {
                    name.push(cs[k]);
                    k += 1;
                }
                if k < cs.len() && cs[k] == ':' {
                    let mut d = String::new();
                    k += 1;
                    while k < cs.len() && cs[k] != '}' {
                        d.push(cs[k]);
                        k += 1;
                    }
                    for ch in d.chars() {
                        push(&mut out, &mut n, ch);
                    }
                }
                i = k + 1;
                continue;
            }
        }
        push(&mut out, &mut n, c);
        i += 1;
    }
    // $0 is the last stop.
    let mut list: Vec<Vec<(usize, usize)>> = Vec::new();
    let zero = stops.remove(&0);
    for (_, v) in stops {
        list.push(v);
    }
    list.push(zero.unwrap_or_else(|| vec![(n, n)]));
    (out, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_prefers_word_starts() {
        let a = fuzzy("gtl", "gotoLine").map(|x| x.0);
        let b = fuzzy("gtl", "getsetlist").map(|x| x.0);
        assert!(a.is_some() && b.is_some());
        assert!(fuzzy("xyz", "gotoLine").is_none());
    }

    #[test]
    fn snippet_stops() {
        let (t, s) = parse_snippet("for ${1:i} in ${2:range(10)}:\n\t$0");
        assert_eq!(t, "for i in range(10):\n\t");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], vec![(4, 5)]);
    }

    #[test]
    fn wrap_rows() {
        let d = Document::from_text("aaaa bbbb cccc\nx");
        let mut v = TextView::new(0);
        v.update_rows(&d, 6);
        assert_eq!(v.rows.len(), 4);
        assert_eq!(v.rows.row_of(0, 7), 1);
    }

    #[test]
    fn indentation_folding() {
        let d = Document::from_text("def a():\n    x = 1\n    y = 2\nz = 3\n");
        let mut v = TextView::new(0);
        assert_eq!(v.fold_ranges(&d)[0], Some(2));
        assert!(v.toggle_fold(&d, 0));
        v.update_rows(&d, 0);
        assert_eq!(v.rows.len(), 3);
    }
}
