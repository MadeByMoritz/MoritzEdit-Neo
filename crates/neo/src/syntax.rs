// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Syntax colouring with TextMate grammars (syntect plus the extended
//! grammar set), coloured in the PinkStarOS palette. Lines are coloured
//! lazily and incrementally: a state is kept per line, an edit only
//! invalidates the lines from the first changed one.

use std::str::FromStr;
use std::sync::OnceLock;

use orbit_kit::theme::Rgba;
use syntect::highlighting::{
    Color, FontStyle, HighlightIterator, HighlightState, Highlighter, ScopeSelectors,
    StyleModifier, Theme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

use crate::colors::{token_rules, Kind};
use crate::lang::Language;
use crate::text::Document;

/// Lines longer than this are not coloured, like VS Code's tokenization
/// limit.
pub const MAX_LINE: usize = 20_000;
/// Lines coloured in one go before the editor asks for another frame.
pub const BUDGET: usize = 4000;

pub fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

fn to_color(c: Rgba) -> Color {
    Color {
        r: c.r,
        g: c.g,
        b: c.b,
        a: 255,
    }
}

/// Build a syntect theme from the token rules of a theme kind.
pub fn build_theme(kind: Kind, fg: Rgba, bg: Rgba) -> Theme {
    let mut scopes = Vec::new();
    for (sel, color, bold, italic) in token_rules(kind) {
        let Ok(scope) = ScopeSelectors::from_str(sel) else {
            continue;
        };
        let mut fs = FontStyle::empty();
        if bold {
            fs |= FontStyle::BOLD;
        }
        if italic {
            fs |= FontStyle::ITALIC;
        }
        scopes.push(ThemeItem {
            scope,
            style: StyleModifier {
                foreground: Some(to_color(color)),
                background: None,
                font_style: Some(fs),
            },
        });
    }
    Theme {
        name: Some("PinkStar".into()),
        author: None,
        settings: ThemeSettings {
            foreground: Some(to_color(fg)),
            background: Some(to_color(bg)),
            ..ThemeSettings::default()
        },
        scopes,
    }
}

/// A coloured piece of a line, in char columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
}

/// The grammar for a language, by name, then by extension.
pub fn syntax_for(lang: &Language, ext: Option<&str>) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    if lang.id == "plaintext" && ext.is_none() {
        return None;
    }
    set.find_syntax_by_name(lang.grammar)
        .or_else(|| ext.and_then(|e| set.find_syntax_by_extension(e)))
        .or_else(|| {
            lang.extensions
                .iter()
                .find_map(|e| set.find_syntax_by_extension(e))
        })
}

/// Colouring state of one document.
pub struct Highlight {
    syntax: Option<&'static SyntaxReference>,
    theme: Theme,
    /// State before each coloured line; `states.len() - 1` lines are done.
    states: Vec<(ParseState, HighlightState)>,
    lines: Vec<Vec<Span>>,
    pub syntax_name: String,
}

impl Highlight {
    pub fn new(lang: &Language, ext: Option<&str>, theme: Theme) -> Self {
        let syntax = syntax_for(lang, ext).filter(|s| s.name != "Plain Text");
        let mut h = Self {
            syntax,
            theme,
            states: Vec::new(),
            lines: Vec::new(),
            syntax_name: syntax.map(|s| s.name.clone()).unwrap_or_default(),
        };
        h.reset();
        h
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.reset();
    }

    fn reset(&mut self) {
        self.states.clear();
        self.lines.clear();
        if let Some(s) = self.syntax {
            let hl = Highlighter::new(&self.theme);
            self.states.push((
                ParseState::new(s),
                HighlightState::new(&hl, ScopeStack::new()),
            ));
        }
    }

    /// Forget lines from `line` on.
    pub fn invalidate(&mut self, line: usize) {
        if self.syntax.is_none() {
            return;
        }
        let keep = line.min(self.lines.len());
        self.lines.truncate(keep);
        self.states.truncate(keep + 1);
    }

    pub fn is_active(&self) -> bool {
        self.syntax.is_some()
    }

    /// Colour lines up to and including `upto`. Returns false when the
    /// budget ran out before.
    pub fn ensure(&mut self, doc: &Document, upto: usize) -> bool {
        let Some(_) = self.syntax else {
            return true;
        };
        if doc.dirty_line < self.lines.len() {
            self.invalidate(doc.dirty_line);
        }
        let upto = upto.min(doc.len_lines().saturating_sub(1));
        let set = syntaxes();
        let hl = Highlighter::new(&self.theme);
        let mut done = 0;
        while self.lines.len() <= upto {
            if done >= BUDGET {
                return false;
            }
            done += 1;
            let index = self.lines.len();
            let Some((mut parse, mut state)) = self.states.last().cloned() else {
                return true;
            };
            let mut text = doc.line(index);
            let spans = if text.len() > MAX_LINE {
                Vec::new()
            } else {
                text.push('\n');
                let ops = parse.parse_line(&text, set).unwrap_or_default();
                let mut spans = Vec::new();
                let mut col = 0usize;
                for (style, piece) in HighlightIterator::new(&mut state, &ops, &text, &hl) {
                    let n = piece.trim_end_matches('\n').chars().count();
                    if n > 0 {
                        let c = style.foreground;
                        spans.push(Span {
                            start: col,
                            end: col + n,
                            color: Rgba::rgb(c.r, c.g, c.b),
                            bold: style.font_style.contains(FontStyle::BOLD),
                            italic: style.font_style.contains(FontStyle::ITALIC),
                        });
                    }
                    col += n;
                }
                spans
            };
            self.lines.push(spans);
            self.states.push((parse, state));
        }
        true
    }

    /// The spans of a coloured line; empty when not coloured (yet).
    pub fn line(&self, line: usize) -> &[Span] {
        self.lines.get(line).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Lines coloured so far.
    pub fn done(&self) -> usize {
        self.lines.len()
    }
}

/// Colour a short piece of code on its own (hovers, Markdown code blocks).
pub fn highlight_snippet(code: &str, lang_hint: &str, theme: &Theme) -> Vec<Vec<Span>> {
    let set = syntaxes();
    let lang = crate::lang::by_id(lang_hint)
        .or_else(|| {
            crate::lang::LANGUAGES.iter().find(|l| {
                l.extensions.contains(&lang_hint) || l.name.eq_ignore_ascii_case(lang_hint)
            })
        })
        .unwrap_or_else(crate::lang::plaintext);
    let Some(syntax) = syntax_for(lang, Some(lang_hint)) else {
        return code.lines().map(|_| Vec::new()).collect();
    };
    let mut doc = Document::from_text(code);
    doc.dirty_line = 0;
    let mut h = Highlight {
        syntax: Some(syntax),
        theme: theme.clone(),
        states: Vec::new(),
        lines: Vec::new(),
        syntax_name: syntax.name.clone(),
    };
    h.reset();
    let _ = set;
    h.ensure(&doc, doc.len_lines());
    h.lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::Colors;

    #[test]
    fn python_gets_colours() {
        let c = Colors::dark();
        let theme = build_theme(Kind::Dark, c.editor_fg, c.editor_bg);
        let doc = Document::from_text("def hello(x):\n    return \"hi\" # note\n");
        let lang = crate::lang::by_id("python").unwrap_or_else(crate::lang::plaintext);
        let mut h = Highlight::new(lang, Some("py"), theme);
        assert!(h.is_active());
        h.ensure(&doc, 1);
        let colors: std::collections::HashSet<_> = h
            .line(1)
            .iter()
            .map(|s| (s.color.r, s.color.g, s.color.b))
            .collect();
        assert!(colors.len() >= 3, "keyword, string and comment differ");
    }
}
