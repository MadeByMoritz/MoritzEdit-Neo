// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Guessing the language of text that has no file name yet (new files,
//! files without an extension), like `workbench.editor.languageDetection`
//! of VS Code: typical lines of each language give points, the language
//! with clearly the most points wins.

use std::sync::LazyLock;

use regex::Regex;

/// A pattern and the points each match gives (at most `MAX_HITS` times).
struct Rule {
    lang: &'static str,
    re: Regex,
    points: i32,
}

const MAX_HITS: i32 = 6;
/// Fewer points than this is no language.
const MIN_SCORE: i32 = 6;
/// Only the first part of a long text is looked at.
const MAX_CHARS: usize = 20_000;

const RULES: &[(&str, &str, i32)] = &[
    // Python
    (
        "python",
        r"(?m)^\s*def \w+\s*\(.*\)\s*(->\s*[^:]+)?:\s*(#.*)?$",
        6,
    ),
    ("python", r"(?m)^\s*class \w+(\(.*\))?:\s*(#.*)?$", 6),
    (
        "python",
        r"(?m)^\s*(from [\w.]+ import [\w*., ()]+|import [\w.]+(\s+as\s+\w+)?(,\s*[\w.]+)*)\s*(#.*)?$",
        3,
    ),
    ("python", r"(?m)^\s*(if|elif|while|with) .+:\s*(#.*)?$", 3),
    ("python", r"(?m)^\s*for \w+(,\s*\w+)* in .+:\s*(#.*)?$", 4),
    ("python", r"(?m)^\s*(else|try|finally):\s*(#.*)?$", 3),
    (
        "python",
        r"(?m)^\s*except(\s+[\w.(), ]+)?(\s+as\s+\w+)?:\s*(#.*)?$",
        5,
    ),
    ("python", r"(?m)^\s*elif ", 4),
    ("python", r#"__name__\s*==\s*["']__main__["']"#, 8),
    ("python", r"\bself\.\w+", 2),
    ("python", r"\bprint\(", 2),
    ("python", r"\b(None|True|False)\b", 1),
    ("python", r"\blambda\s+\w*.*:", 2),
    ("python", r#"\bf["']"#, 2),
    ("python", r"\b(range|len|enumerate|isinstance)\(", 1),
    ("python", r"(?m)^\s*return\b[^;]*$", 1),
    ("python", r"(?m)[{};]\s*$", -2),
    // Rust
    ("rust", r"\bfn\s+\w+\s*(<[^>]*>)?\s*\(", 5),
    ("rust", r"\blet\s+mut\b", 5),
    ("rust", r"(?m)^\s*use\s+\w+(::[\w{}*, ]+)+;", 5),
    (
        "rust",
        r"\bimpl\b(<.*>)?\s+[\w:<>]+(\s+for\s+[\w:<>]+)?\s*\{",
        5,
    ),
    ("rust", r"\b(println|format|vec|eprintln|assert_eq)!\(", 6),
    (
        "rust",
        r"\bpub(\(crate\))?\s+(fn|struct|enum|mod|trait|const)\b",
        5,
    ),
    ("rust", r"#\[(derive|cfg|test)", 6),
    ("rust", r"&mut\s+\w+|&'\w+", 3),
    ("rust", r"\bmatch\s+.+\{", 2),
    ("rust", r"::new\(", 2),
    // Go
    ("go", r"(?m)^package\s+\w+\s*$", 6),
    ("go", r"\bfunc\s+(\(\w+\s+\*?\w+\)\s+)?\w+\(", 6),
    ("go", r"\w+\s*:=\s*", 3),
    ("go", r"\bfmt\.(Print|Sprint|Errorf)", 6),
    ("go", r"\berr\s*!=\s*nil\b", 6),
    // JavaScript and TypeScript
    ("javascript", r"\bconst\s+\w+\s*=\s*", 2),
    ("javascript", r"\bfunction\s*\w*\s*\([^)]*\)\s*\{", 4),
    ("javascript", r"=>\s*[{(]?", 2),
    ("javascript", r"\bconsole\.(log|error|warn)\(", 5),
    ("javascript", r#"\brequire\(["']"#, 5),
    ("javascript", r#"(?m)^\s*import\s+.*\s+from\s+["']"#, 4),
    (
        "javascript",
        r"(?m)^\s*export\s+(default|const|function|class)\b",
        4,
    ),
    ("javascript", r"\b(document|window)\.\w+", 4),
    ("javascript", r"===|!==", 3),
    (
        "typescript",
        r"\bconst\s+\w+\s*(:\s*[\w<>\[\]|]+)?\s*=\s*",
        2,
    ),
    ("typescript", r"\bconsole\.(log|error|warn)\(", 5),
    ("typescript", r#"(?m)^\s*import\s+.*\s+from\s+["']"#, 4),
    (
        "typescript",
        r"(?m)^\s*export\s+(default|const|function|class|interface|type)\b",
        4,
    ),
    ("typescript", r"===|!==", 3),
    ("typescript", r"=>\s*[{(]?", 2),
    (
        "typescript",
        r":\s*(string|number|boolean|any|void|unknown|never)\b",
        5,
    ),
    ("typescript", r"(?m)^\s*(export\s+)?interface\s+\w+", 5),
    ("typescript", r"(?m)^\s*(export\s+)?type\s+\w+\s*=", 5),
    // C and C++
    ("c", r#"(?m)^\s*#include\s*[<"]"#, 5),
    ("c", r"\bint\s+main\s*\(", 4),
    ("c", r"\b(printf|scanf|malloc|free|sizeof)\s*\(", 3),
    ("c", r"\b(struct|typedef)\s+\w+", 2),
    ("cpp", r#"(?m)^\s*#include\s*[<"]"#, 5),
    ("cpp", r"\bint\s+main\s*\(", 4),
    ("cpp", r"\bstd::", 6),
    ("cpp", r"\b(cout|cin|cerr)\s*(<<|>>)", 6),
    (
        "cpp",
        r"(?m)^\s*(template\s*<|namespace\s+\w+|using\s+namespace\b)",
        5,
    ),
    ("cpp", r"(?m)^\s*class\s+\w+(\s*:\s*public\s+\w+)?\s*\{", 3),
    // Java, C#, Kotlin
    (
        "java",
        r"\bpublic\s+(static\s+)?(final\s+)?(class|void|interface|enum)\b",
        5,
    ),
    ("java", r"\bSystem\.out\.print", 8),
    ("java", r"(?m)^package\s+[\w.]+;", 6),
    ("java", r"(?m)^import\s+[\w.]+(\.\*)?;", 5),
    ("java", r"@Override\b", 5),
    ("java", r"\bString\[\]\s+args\b", 6),
    ("csharp", r"(?m)^using\s+System(\.[\w.]+)?;", 8),
    ("csharp", r"\bConsole\.Write(Line)?\(", 8),
    ("csharp", r"(?m)^\s*namespace\s+[\w.]+", 3),
    (
        "csharp",
        r"\b(public|private)\s+(async\s+)?(Task|void|string|int|bool)\s+\w+\(",
        2,
    ),
    ("kotlin", r"\bfun\s+\w+\s*\(", 6),
    ("kotlin", r"\bval\s+\w+\s*(:\s*\w+)?\s*=", 4),
    // Shell
    (
        "shellscript",
        r"(?m)^\s*(if\s+\[|then\s*$|fi\s*$|do\s*$|done\s*$|esac\s*$)",
        4,
    ),
    ("shellscript", r"(?m)^\s*export\s+\w+=", 4),
    ("shellscript", r"\$\{\w+[}:#%/]|\$\(\w", 2),
    ("shellscript", r#"(?m)^\s*echo\s+["$\w-]"#, 3),
    (
        "shellscript",
        r"(?m)^\s*(sudo|apt|apt-get|cd|mkdir|chmod|chown|cp|mv|rm|ls|grep|cargo|git)\s+[\w./~-]",
        3,
    ),
    ("shellscript", r"(?m)^\s*\w+=\S*\s*$", 1),
    // PHP, Ruby, Lua, Perl
    ("php", r"<\?php", 12),
    ("php", r"\$\w+\s*=\s*", 2),
    ("php", r"\$this->", 5),
    ("ruby", r"\bputs\s", 4),
    ("ruby", r#"(?m)^\s*require(_relative)?\s+["']"#, 5),
    ("ruby", r"\.each(_with_index)?\s+do\s*\|", 6),
    ("ruby", r"\battr_(accessor|reader|writer)\b", 6),
    ("ruby", r"(?m)^\s*def\s+\w+[?!]?(\(.*\))?\s*$", 3),
    ("ruby", r"(?m)^\s*end\s*$", 2),
    ("lua", r"\blocal\s+\w+(\s*,\s*\w+)*\s*=", 5),
    ("lua", r"\bfunction\s+[\w.:]+\s*\(", 2),
    ("lua", r"~=", 3),
    ("lua", r"--\[\[", 6),
    ("lua", r"(?m)^\s*end\s*$", 2),
    // Markup and data
    ("html", r"(?i)<!doctype\s+html", 12),
    (
        "html",
        r"(?i)</?(html|head|body|div|span|script|style|table|ul|li|a\s+href)\b",
        3,
    ),
    ("xml", r"<\?xml\s", 12),
    (
        "css",
        r"(?m)^\s*[.#]?[\w-]+([\s>+~,]+[.#]?[\w:-]+)*\s*\{\s*$",
        2,
    ),
    ("css", r"(?m)^\s*[\w-]+\s*:\s*[^;{}]+;\s*$", 2),
    ("css", r"@(media|import|keyframes|font-face)\b", 5),
    ("css", r"\b\d+(px|em|rem|vh|vw);|#[0-9a-fA-F]{3,6};", 3),
    ("markdown", r"(?m)^#{1,6}\s+\S", 1),
    ("markdown", r"\[[^\]]+\]\([^)]+\)", 4),
    ("markdown", r"(?m)^```", 4),
    ("markdown", r"\*\*[^*\n]+\*\*", 2),
    ("markdown", r"(?m)^\s*[-*]\s+\S", 1),
    ("markdown", r"(?m)^>\s", 2),
    ("yaml", r"(?m)^---\s*$", 3),
    ("yaml", r"(?m)^\s*-\s+[\w-]+:\s", 3),
    ("yaml", r"(?m)^[\w-]+:\s*$", 2),
    ("yaml", r"(?m)^\s*[\w-]+:\s+[^{(;]+$", 1),
    ("toml", r"(?m)^\[\[?[\w.-]+\]\]?\s*$", 4),
    ("toml", r#"(?m)^[\w-]+\s*=\s*("|'|\d|\[|\{|true|false)"#, 3),
    ("sql", r"(?is)\bselect\b.+\bfrom\b", 6),
    (
        "sql",
        r"(?i)\b(insert\s+into|create\s+table|update\s+\w+\s+set|delete\s+from|alter\s+table)\b",
        7,
    ),
    ("dockerfile", r"(?m)^FROM\s+\S+", 6),
    (
        "dockerfile",
        r"(?m)^(RUN|COPY|WORKDIR|ENTRYPOINT|CMD|EXPOSE|ENV|ARG)\s",
        4,
    ),
    ("makefile", r"(?m)^[\w./-]+\s*:[^=\n]*\n\t", 6),
    ("makefile", r"(?m)^\.PHONY\s*:", 8),
];

static COMPILED: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    RULES
        .iter()
        .filter_map(|(lang, re, points)| {
            Regex::new(re).ok().map(|re| Rule {
                lang,
                re,
                points: *points,
            })
        })
        .collect()
});

/// The language `text` most likely is, if it looks like one at all.
pub fn guess(text: &str) -> Option<&'static str> {
    let text = match text.char_indices().nth(MAX_CHARS) {
        Some((i, _)) => &text[..i],
        None => text,
    };
    let trimmed = text.trim();
    // Very short text says nothing; the points decide the rest.
    if trimmed.len() < 5 {
        return None;
    }
    // A shebang names the language.
    if trimmed.starts_with("#!") {
        let first = trimmed.lines().next().unwrap_or("");
        let l = crate::lang::detect(None, first);
        if l.id != "plaintext" {
            return Some(l.id);
        }
    }
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return Some("json");
    }
    let mut scores: Vec<(&'static str, i32)> = Vec::new();
    for rule in COMPILED.iter() {
        let hits = rule.re.find_iter(text).take(MAX_HITS as usize).count() as i32;
        if hits == 0 {
            continue;
        }
        match scores.iter_mut().find(|(l, _)| *l == rule.lang) {
            Some((_, s)) => *s += hits * rule.points,
            None => scores.push((rule.lang, hits * rule.points)),
        }
    }
    scores.sort_by_key(|a| std::cmp::Reverse(a.1));
    let (best, top) = *scores.first()?;
    let second = scores.get(1).map_or(0, |s| s.1);
    // Clearly ahead; TypeScript and C++ contain their smaller siblings, so
    // they only need to be ahead at all.
    let sibling = matches!(
        (best, scores.get(1).map(|s| s.0)),
        ("typescript", Some("javascript"))
            | ("cpp", Some("c"))
            | ("javascript", Some("typescript"))
            | ("c", Some("cpp"))
    );
    if top >= MIN_SCORE && (top - second >= 3 || (sibling && top > second)) {
        Some(best)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::guess;

    #[test]
    fn python() {
        let t = "import os\n\ndef main():\n    for f in os.listdir('.'):\n        print(f)\n\nif __name__ == '__main__':\n    main()\n";
        assert_eq!(guess(t), Some("python"));
        let t = "class Hund:\n    def __init__(self, name):\n        self.name = name\n";
        assert_eq!(guess(t), Some("python"));
        assert_eq!(
            guess("x = 5\nprint(x)\nif x > 3:\n    print('gross')\n"),
            Some("python")
        );
        // One line is enough to indent the next one right.
        assert_eq!(guess("def f(x):"), Some("python"));
    }

    #[test]
    fn others() {
        assert_eq!(
            guess("fn main() {\n    let mut x = 5;\n    println!(\"{x}\");\n}\n"),
            Some("rust")
        );
        assert_eq!(
            guess("#include <stdio.h>\n\nint main(void) {\n    printf(\"hi\\n\");\n    return 0;\n}\n"),
            Some("c")
        );
        assert_eq!(
            guess("#include <iostream>\nint main() {\n    std::cout << \"hi\";\n}\n"),
            Some("cpp")
        );
        assert_eq!(
            guess("package main\n\nimport \"fmt\"\n\nfunc main() {\n    fmt.Println(\"hi\")\n}\n"),
            Some("go")
        );
        assert_eq!(
            guess("const x = require('fs');\nfunction f(a) {\n  console.log(a === 1);\n}\n"),
            Some("javascript")
        );
        assert_eq!(guess("{\"a\": 1, \"b\": [true, null]}"), Some("json"));
        assert_eq!(guess("#!/bin/bash\necho hallo\n"), Some("shellscript"));
        assert_eq!(
            guess("SELECT name, age FROM users WHERE age > 18;"),
            Some("sql")
        );
        assert_eq!(
            guess("public class Main {\n  public static void main(String[] args) {\n    System.out.println(\"hi\");\n  }\n}\n"),
            Some("java")
        );
    }

    #[test]
    fn prose_stays_plain() {
        assert_eq!(
            guess("Einkaufsliste: Milch, Brot und Butter für morgen früh."),
            None
        );
        assert_eq!(guess("hi"), None);
    }
}
