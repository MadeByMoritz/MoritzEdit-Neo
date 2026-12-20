// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Find and replace inside one document.

use regex::{Regex, RegexBuilder};

use super::buffer::Document;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub preserve_case: bool,
    pub in_selection: bool,
}

/// Build the regular expression for a query.
pub fn build(query: &str, opts: &FindOptions) -> Result<Regex, regex::Error> {
    let mut pat = if opts.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if opts.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    RegexBuilder::new(&pat)
        .case_insensitive(!opts.case_sensitive)
        .multi_line(true)
        .size_limit(1 << 24)
        .build()
}

/// All matches as char ranges, at most `limit`.
pub fn find_all(doc: &Document, re: &Regex, limit: usize) -> Vec<(usize, usize)> {
    let text = doc.text();
    let mut out = Vec::new();
    // Byte to char conversion walking forward once.
    let mut char_pos = 0usize;
    let mut byte_pos = 0usize;
    for m in re.find_iter(&text) {
        if m.start() == m.end() {
            continue;
        }
        char_pos += text[byte_pos..m.start()].chars().count();
        let len = m.as_str().chars().count();
        out.push((char_pos, char_pos + len));
        char_pos += len;
        byte_pos = m.end();
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// The replacement text for one match, with `$1` groups for regexes and
/// the case of the match kept when asked.
pub fn replacement(re: &Regex, matched: &str, replace: &str, opts: &FindOptions) -> String {
    let mut out = if opts.regex {
        let mut dst = String::new();
        if let Some(caps) = re.captures(matched) {
            caps.expand(&unescape(replace), &mut dst);
        } else {
            dst = replace.to_owned();
        }
        dst
    } else {
        replace.to_owned()
    };
    if opts.preserve_case {
        if matched.chars().all(|c| !c.is_lowercase()) && matched.chars().any(char::is_uppercase) {
            out = out.to_uppercase();
        } else if matched.chars().next().is_some_and(char::is_uppercase) {
            let mut cs = out.chars();
            if let Some(f) = cs.next() {
                out = f.to_uppercase().chain(cs).collect();
            }
        }
    }
    out
}

/// `\n` and `\t` in replacement strings, like VS Code.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        if c == '\\' {
            match cs.peek() {
                Some('n') => {
                    out.push('\n');
                    cs.next();
                }
                Some('t') => {
                    out.push('\t');
                    cs.next();
                }
                Some('\\') => {
                    out.push('\\');
                    cs.next();
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_and_regex() {
        let d = Document::from_text("foo food Foo\nfoo");
        let mut o = FindOptions::default();
        let re = build("foo", &o).unwrap();
        assert_eq!(find_all(&d, &re, 100).len(), 4);
        o.whole_word = true;
        o.case_sensitive = true;
        let re = build("foo", &o).unwrap();
        assert_eq!(find_all(&d, &re, 100), vec![(0, 3), (13, 16)]);
    }

    #[test]
    fn regex_groups_and_case() {
        let o = FindOptions {
            regex: true,
            ..Default::default()
        };
        let re = build(r"(\w+)@(\w+)", &o).unwrap();
        assert_eq!(replacement(&re, "a@b", "$2@$1", &o), "b@a");
        let p = FindOptions {
            preserve_case: true,
            ..Default::default()
        };
        let re = build("hello", &p).unwrap();
        assert_eq!(replacement(&re, "Hello", "world", &p), "World");
        assert_eq!(replacement(&re, "HELLO", "world", &p), "WORLD");
    }
}
