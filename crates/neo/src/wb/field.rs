// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! A one-line text input used by the quick input, the find widget, the
//! search view and inline renames.

use orbit_kit::event::{KeyEvent, Keysym};
use orbit_kit::Cx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The key was not for the field.
    Ignored,
    /// Caret or selection moved.
    Moved,
    /// The text changed.
    Changed,
    Submit,
    Cancel,
}

#[derive(Debug, Clone, Default)]
pub struct LineInput {
    pub text: String,
    /// Byte offsets.
    pub caret: usize,
    pub anchor: usize,
}

fn prev_boundary(s: &str, i: usize) -> usize {
    s[..i].char_indices().last().map_or(0, |(p, _)| p)
}

fn next_boundary(s: &str, i: usize) -> usize {
    s[i..].chars().next().map_or(i, |c| i + c.len_utf8())
}

fn word_prev(s: &str, i: usize) -> usize {
    let mut p = i;
    while p > 0 {
        let q = prev_boundary(s, p);
        if s[q..p].chars().all(char::is_alphanumeric) {
            break;
        }
        p = q;
    }
    while p > 0 {
        let q = prev_boundary(s, p);
        if !s[q..p].chars().all(char::is_alphanumeric) {
            break;
        }
        p = q;
    }
    p
}

fn word_next(s: &str, i: usize) -> usize {
    let mut p = i;
    while p < s.len() {
        let q = next_boundary(s, p);
        if s[p..q].chars().all(char::is_alphanumeric) {
            break;
        }
        p = q;
    }
    while p < s.len() {
        let q = next_boundary(s, p);
        if !s[p..q].chars().all(char::is_alphanumeric) {
            break;
        }
        p = q;
    }
    p
}

impl LineInput {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            caret: text.len(),
            anchor: 0,
        }
    }

    pub fn set(&mut self, text: &str) {
        self.text = text.to_owned();
        self.caret = self.text.len();
        self.anchor = self.caret;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.caret
    }

    fn delete_selection(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        let (a, b) = self.selection();
        self.text.replace_range(a..b, "");
        self.caret = a;
        self.anchor = a;
        true
    }

    pub fn insert(&mut self, s: &str) {
        self.delete_selection();
        let clean: String = s.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        self.text.insert_str(self.caret, &clean);
        self.caret += clean.len();
        self.anchor = self.caret;
    }

    fn move_to(&mut self, to: usize, extend: bool) {
        self.caret = to.min(self.text.len());
        if !extend {
            self.anchor = self.caret;
        }
    }

    /// Feed a key. Clipboard keys use the context.
    pub fn key(&mut self, cx: &mut Cx<'_>, k: &KeyEvent) -> Outcome {
        if !k.pressed {
            return Outcome::Ignored;
        }
        let m = k.mods;
        let shift = m.shift;
        match k.keysym {
            Keysym::ESCAPE => return Outcome::Cancel,
            s if s.is_enter() => return Outcome::Submit,
            Keysym::LEFT => {
                let to = if m.ctrl {
                    word_prev(&self.text, self.caret)
                } else if self.has_selection() && !shift {
                    self.selection().0
                } else {
                    prev_boundary(&self.text, self.caret)
                };
                self.move_to(to, shift);
                return Outcome::Moved;
            }
            Keysym::RIGHT => {
                let to = if m.ctrl {
                    word_next(&self.text, self.caret)
                } else if self.has_selection() && !shift {
                    self.selection().1
                } else {
                    next_boundary(&self.text, self.caret)
                };
                self.move_to(to, shift);
                return Outcome::Moved;
            }
            Keysym::HOME => {
                self.move_to(0, shift);
                return Outcome::Moved;
            }
            Keysym::END => {
                self.move_to(self.text.len(), shift);
                return Outcome::Moved;
            }
            Keysym::BACKSPACE => {
                if !self.delete_selection() {
                    if self.caret == 0 {
                        return Outcome::Moved;
                    }
                    let from = if m.ctrl {
                        word_prev(&self.text, self.caret)
                    } else {
                        prev_boundary(&self.text, self.caret)
                    };
                    self.text.replace_range(from..self.caret, "");
                    self.caret = from;
                    self.anchor = from;
                }
                return Outcome::Changed;
            }
            Keysym::DELETE => {
                if !self.delete_selection() {
                    if self.caret >= self.text.len() {
                        return Outcome::Moved;
                    }
                    let to = if m.ctrl {
                        word_next(&self.text, self.caret)
                    } else {
                        next_boundary(&self.text, self.caret)
                    };
                    self.text.replace_range(self.caret..to, "");
                }
                return Outcome::Changed;
            }
            _ => {}
        }
        if m.ctrl && !m.alt {
            match k.keysym.letter() {
                Some('a') => {
                    self.select_all();
                    return Outcome::Moved;
                }
                Some('c') => {
                    if self.has_selection() {
                        let (a, b) = self.selection();
                        cx.set_clipboard(self.text[a..b].to_owned());
                    }
                    return Outcome::Moved;
                }
                Some('x') => {
                    if self.has_selection() {
                        let (a, b) = self.selection();
                        cx.set_clipboard(self.text[a..b].to_owned());
                        self.delete_selection();
                        return Outcome::Changed;
                    }
                    return Outcome::Moved;
                }
                Some('v') => {
                    if let Some(t) = cx.clipboard() {
                        self.insert(&t);
                        return Outcome::Changed;
                    }
                    return Outcome::Moved;
                }
                _ => return Outcome::Ignored,
            }
        }
        if m.alt || m.logo {
            return Outcome::Ignored;
        }
        if let Some(t) = &k.text {
            if !t.is_empty() && t.chars().all(|c| !c.is_control()) {
                self.insert(t);
                return Outcome::Changed;
            }
        }
        Outcome::Ignored
    }

    /// Byte offset nearest to `x` (logical) with the given measure.
    pub fn hit(&self, x: f32, measure: impl Fn(&str) -> f32) -> usize {
        let mut best = 0;
        let mut best_d = f32::MAX;
        for (i, _) in self
            .text
            .char_indices()
            .chain(std::iter::once((self.text.len(), ' ')))
        {
            let d = (measure(&self.text[..i]) - x).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        best
    }
}
