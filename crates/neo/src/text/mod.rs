// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Text model and editing operations, without any drawing.

pub mod buffer;
pub mod edit;
pub mod find;

pub use buffer::{Change, Document, EditKind, Eol, Sel};

/// Cells a character takes in a monospace grid.
pub fn char_width(c: char) -> usize {
    if (c as u32) < 0x7f {
        return 1;
    }
    unicode_width::UnicodeWidthChar::width(c)
        .unwrap_or(1)
        .max(1)
}

/// Character classes for word movement, like VS Code's
/// `editor.wordSeparators`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharClass {
    Space,
    Word,
    Separator,
    Newline,
}

pub const WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

pub fn class(c: char) -> CharClass {
    if c == '\n' {
        CharClass::Newline
    } else if c.is_whitespace() {
        CharClass::Space
    } else if WORD_SEPARATORS.contains(c) {
        CharClass::Separator
    } else {
        CharClass::Word
    }
}

pub fn is_word_char(c: char) -> bool {
    class(c) == CharClass::Word
}
