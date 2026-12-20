// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Languages: how a file is recognised, its comments and brackets, which
//! grammar colours it and which language server knows it.

use std::path::Path;

/// Everything the editor knows about one language.
#[derive(Debug, Clone, Copy)]
pub struct Language {
    /// Identifier as in VS Code (`python`, `rust`, `typescriptreact`).
    pub id: &'static str,
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    /// Whole file names (`Makefile`, `Dockerfile`).
    pub filenames: &'static [&'static str],
    /// Interpreters named in a `#!` line.
    pub shebangs: &'static [&'static str],
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
    /// Grammar name in the syntax set; the extension is tried as well.
    pub grammar: &'static str,
    /// Language server: program and arguments, tried in order.
    pub servers: &'static [&'static [&'static str]],
    /// Indent after a line ending in one of these.
    pub indent_after: &'static [&'static str],
}

const C_LIKE: &[&str] = &["{", "(", "["];
const PY_INDENT: &[&str] = &[":", "{", "(", "["];
const NONE: &[&str] = &[];

macro_rules! lang {
    ($id:expr, $name:expr, ext [$($e:expr),*], files [$($f:expr),*], she [$($s:expr),*], $lc:expr, $bc:expr, $gram:expr, servers [$($srv:expr),*], $ind:expr) => {
        Language {
            id: $id,
            name: $name,
            extensions: &[$($e),*],
            filenames: &[$($f),*],
            shebangs: &[$($s),*],
            line_comment: $lc,
            block_comment: $bc,
            grammar: $gram,
            servers: &[$($srv),*],
            indent_after: $ind,
        }
    };
}

const SLASH: Option<&str> = Some("//");
const HASH: Option<&str> = Some("#");
const DASH: Option<&str> = Some("--");
const CBLOCK: Option<(&str, &str)> = Some(("/*", "*/"));
const XBLOCK: Option<(&str, &str)> = Some(("<!--", "-->"));

pub static LANGUAGES: &[Language] = &[
    lang!("plaintext", "Plain Text", ext ["txt", "text", "log"], files [], she [], None, None, "Plain Text", servers [], NONE),
    lang!("python", "Python", ext ["py", "pyw", "pyi", "pyx", "rpy", "gyp", "gypi", "py3"], files ["SConstruct", "SConscript"], she ["python", "python3", "python2"], HASH, Some(("\"\"\"", "\"\"\"")), "Python", servers [&["pylsp"], &["pyright-langserver", "--stdio"], &["basedpyright-langserver", "--stdio"], &["jedi-language-server"]], PY_INDENT),
    lang!("rust", "Rust", ext ["rs"], files [], she [], SLASH, CBLOCK, "Rust", servers [&["rust-analyzer"]], C_LIKE),
    lang!("c", "C", ext ["c", "h", "i"], files [], she [], SLASH, CBLOCK, "C", servers [&["clangd"], &["ccls"]], C_LIKE),
    lang!("cpp", "C++", ext ["cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++", "ino", "inl", "ipp", "tpp"], files [], she [], SLASH, CBLOCK, "C++", servers [&["clangd"], &["ccls"]], C_LIKE),
    lang!("csharp", "C#", ext ["cs", "csx", "cake"], files [], she [], SLASH, CBLOCK, "C#", servers [&["csharp-ls"], &["OmniSharp", "-lsp"]], C_LIKE),
    lang!("java", "Java", ext ["java", "jav"], files [], she [], SLASH, CBLOCK, "Java", servers [&["jdtls"]], C_LIKE),
    lang!("kotlin", "Kotlin", ext ["kt", "kts"], files [], she [], SLASH, CBLOCK, "Kotlin", servers [&["kotlin-language-server"]], C_LIKE),
    lang!("scala", "Scala", ext ["scala", "sc", "sbt"], files [], she [], SLASH, CBLOCK, "Scala", servers [&["metals"]], C_LIKE),
    lang!("go", "Go", ext ["go"], files [], she [], SLASH, CBLOCK, "Go", servers [&["gopls"]], C_LIKE),
    lang!("javascript", "JavaScript", ext ["js", "mjs", "cjs", "es6", "pac"], files ["jakefile"], she ["node", "nodejs", "deno", "bun"], SLASH, CBLOCK, "JavaScript", servers [&["typescript-language-server", "--stdio"]], C_LIKE),
    lang!("javascriptreact", "JavaScript JSX", ext ["jsx"], files [], she [], SLASH, CBLOCK, "JavaScript (Babel)", servers [&["typescript-language-server", "--stdio"]], C_LIKE),
    lang!("typescript", "TypeScript", ext ["ts", "cts", "mts"], files [], she ["ts-node"], SLASH, CBLOCK, "TypeScript", servers [&["typescript-language-server", "--stdio"]], C_LIKE),
    lang!("typescriptreact", "TypeScript JSX", ext ["tsx"], files [], she [], SLASH, CBLOCK, "TypeScriptReact", servers [&["typescript-language-server", "--stdio"]], C_LIKE),
    lang!("json", "JSON", ext ["json", "bowerrc", "jscsrc", "webmanifest", "js.map", "css.map", "ts.map", "har", "jslintrc", "jsonld", "geojson", "ipynb", "vuerc"], files [".watchmanconfig", "composer.lock"], she [], None, None, "JSON", servers [&["vscode-json-language-server", "--stdio"], &["vscode-json-languageserver", "--stdio"]], C_LIKE),
    lang!("jsonc", "JSON with Comments", ext ["jsonc", "code-workspace", "code-snippets"], files ["settings.json", "keybindings.json", "tasks.json", "launch.json", "tsconfig.json", "jsconfig.json", ".eslintrc", ".eslintrc.json", ".babelrc", ".jshintrc", ".swcrc", "devcontainer.json", "extensions.json"], she [], SLASH, CBLOCK, "JSON", servers [&["vscode-json-language-server", "--stdio"]], C_LIKE),
    lang!("html", "HTML", ext ["html", "htm", "shtml", "xhtml", "xht", "mdoc", "jsp", "asp", "aspx", "jshtm", "volt", "ejs", "rhtml"], files [], she [], None, XBLOCK, "HTML", servers [&["vscode-html-language-server", "--stdio"]], NONE),
    lang!("css", "CSS", ext ["css"], files [], she [], None, CBLOCK, "CSS", servers [&["vscode-css-language-server", "--stdio"]], C_LIKE),
    lang!("scss", "SCSS", ext ["scss"], files [], she [], SLASH, CBLOCK, "SCSS", servers [&["vscode-css-language-server", "--stdio"]], C_LIKE),
    lang!("sass", "Sass", ext ["sass"], files [], she [], SLASH, CBLOCK, "Sass", servers [], NONE),
    lang!("less", "Less", ext ["less"], files [], she [], SLASH, CBLOCK, "LESS", servers [&["vscode-css-language-server", "--stdio"]], C_LIKE),
    lang!("xml", "XML", ext ["xml", "xsd", "xsl", "xslt", "svg", "plist", "csproj", "fsproj", "vbproj", "props", "targets", "nuspec", "resx", "xaml", "rss", "atom", "opml", "wsdl", "glade", "ui", "kml", "gpx", "tmlanguage", "tmtheme", "xliff", "xlf", "dtd"], files [], she [], None, XBLOCK, "XML", servers [&["lemminx"]], NONE),
    lang!("markdown", "Markdown", ext ["md", "mkd", "mdwn", "mdown", "markdown", "markdn", "mdtxt", "mdtext", "workbook"], files [], she [], None, XBLOCK, "Markdown", servers [&["marksman", "server"]], NONE),
    lang!("shellscript", "Shell Script", ext ["sh", "bash", "bashrc", "bash_aliases", "bash_profile", "bash_login", "ebuild", "profile", "bash_logout", "xprofile", "xsession", "xsessionrc", "zsh", "zshrc", "zprofile", "zlogin", "zlogout", "zshenv", "zsh-theme", "ksh", "csh", "cshrc", "tcshrc", "yashrc", "yash_profile", "install"], files ["APKBUILD", "PKGBUILD", ".envrc", ".hushlogin", "zshrc", "zshenv", "zlogin", "zprofile", "zlogout", "bashrc_Apple_Terminal", "zshrc_Apple_Terminal", ".bashrc", ".zshrc", ".profile"], she ["bash", "sh", "zsh", "ksh", "dash", "ash"], HASH, None, "Bourne Again Shell (bash)", servers [&["bash-language-server", "start"]], NONE),
    lang!("fish", "Fish", ext ["fish"], files [], she ["fish"], HASH, None, "Fish", servers [], NONE),
    lang!("powershell", "PowerShell", ext ["ps1", "psm1", "psd1", "pssc", "psrc"], files [], she ["pwsh"], HASH, Some(("<#", "#>")), "PowerShell", servers [], C_LIKE),
    lang!("bat", "Batch", ext ["bat", "cmd"], files [], she [], Some("@REM"), None, "Batch File", servers [], NONE),
    lang!("yaml", "YAML", ext ["yml", "yaml", "eyaml", "eyml", "cff", "yaml-tmlanguage", "yaml-tmpreferences", "yaml-tmtheme"], files [".clang-format", ".clang-tidy", ".clangd"], she [], HASH, None, "YAML", servers [&["yaml-language-server", "--stdio"]], &[":"]),
    lang!("toml", "TOML", ext ["toml"], files ["Cargo.lock", "Pipfile", "poetry.lock", "uv.lock"], she [], HASH, None, "TOML", servers [&["taplo", "lsp", "stdio"]], NONE),
    lang!("ini", "Ini", ext ["ini", "cfg", "conf", "properties", "desktop", "service", "socket", "timer", "mount", "target", "path", "slice", "network", "netdev", "link", "editorconfig", "gitconfig", "repo"], files [".gitconfig", ".editorconfig", "pylintrc", ".pylintrc", "setup.cfg", "tox.ini", ".npmrc", "mimeapps.list"], she [], HASH, None, "INI", servers [], NONE),
    lang!("dockerfile", "Docker", ext ["dockerfile", "containerfile"], files ["Dockerfile", "Containerfile"], she [], HASH, None, "Dockerfile", servers [&["docker-langserver", "--stdio"]], NONE),
    lang!("makefile", "Makefile", ext ["mak", "mk"], files ["Makefile", "makefile", "GNUmakefile", "OCamlMakefile", "Kbuild"], she ["make"], HASH, None, "Makefile", servers [], &[":"]),
    lang!("cmake", "CMake", ext ["cmake"], files ["CMakeLists.txt"], she [], HASH, None, "CMake", servers [&["cmake-language-server"]], &["("]),
    lang!("ruby", "Ruby", ext ["rb", "rbx", "rjs", "gemspec", "rake", "ru", "erb", "podspec", "rbi"], files ["rakefile", "gemfile", "guardfile", "podfile", "capfile", "Rakefile", "Gemfile", "Vagrantfile", "Brewfile", "Fastfile"], she ["ruby"], HASH, Some(("=begin", "=end")), "Ruby", servers [&["ruby-lsp"], &["solargraph", "stdio"]], &["do", "{", "(", "["]),
    lang!("php", "PHP", ext ["php", "php4", "php5", "phtml", "ctp"], files [], she ["php"], SLASH, CBLOCK, "PHP", servers [&["intelephense", "--stdio"], &["phpactor", "language-server"]], C_LIKE),
    lang!("perl", "Perl", ext ["pl", "pm", "pod", "t", "psgi"], files [], she ["perl"], HASH, None, "Perl", servers [&["perlnavigator"]], C_LIKE),
    lang!("lua", "Lua", ext ["lua"], files [], she ["lua"], DASH, Some(("--[[", "]]")), "Lua", servers [&["lua-language-server"]], &["then", "do", "{", "(", "function()"]),
    lang!("sql", "SQL", ext ["sql", "dsql", "ddl", "dml", "psql"], files [], she [], DASH, CBLOCK, "SQL", servers [&["sqls"]], &["("]),
    lang!("r", "R", ext ["r", "rhistory", "rprofile", "rt"], files [], she ["Rscript"], HASH, None, "R", servers [&["R", "--slave", "-e", "languageserver::run()"]], C_LIKE),
    lang!("haskell", "Haskell", ext ["hs", "lhs"], files [], she ["runhaskell"], DASH, Some(("{-", "-}")), "Haskell", servers [&["haskell-language-server-wrapper", "--lsp"]], NONE),
    lang!("ocaml", "OCaml", ext ["ml", "mli", "mll", "mly"], files [], she [], None, Some(("(*", "*)")), "OCaml", servers [&["ocamllsp"]], NONE),
    lang!("erlang", "Erlang", ext ["erl", "hrl"], files [], she [], Some("%"), None, "Erlang", servers [&["erlang_ls"]], NONE),
    lang!("elixir", "Elixir", ext ["ex", "exs"], files [], she ["elixir"], HASH, None, "Elixir", servers [&["elixir-ls"]], &["do", "->"]),
    lang!("clojure", "Clojure", ext ["clj", "cljs", "cljc", "cljx", "clojure", "edn"], files [], she [], Some(";"), None, "Clojure", servers [&["clojure-lsp"]], NONE),
    lang!("lisp", "Lisp", ext ["lisp", "lsp", "cl", "el", "scm", "ss", "rkt"], files [], she [], Some(";"), None, "Lisp", servers [], NONE),
    lang!("dart", "Dart", ext ["dart"], files [], she [], SLASH, CBLOCK, "Dart", servers [&["dart", "language-server"]], C_LIKE),
    lang!("swift", "Swift", ext ["swift"], files [], she [], SLASH, CBLOCK, "Swift", servers [&["sourcekit-lsp"]], C_LIKE),
    lang!("objective-c", "Objective-C", ext ["m"], files [], she [], SLASH, CBLOCK, "Objective-C", servers [&["clangd"]], C_LIKE),
    lang!("objective-cpp", "Objective-C++", ext ["mm"], files [], she [], SLASH, CBLOCK, "Objective-C++", servers [&["clangd"]], C_LIKE),
    lang!("zig", "Zig", ext ["zig", "zon"], files [], she [], SLASH, None, "Zig", servers [&["zls"]], C_LIKE),
    lang!("nim", "Nim", ext ["nim", "nims", "nimble"], files [], she [], HASH, Some(("#[", "]#")), "Nim", servers [&["nimlangserver"]], PY_INDENT),
    lang!("d", "D", ext ["d", "di"], files [], she [], SLASH, CBLOCK, "D", servers [&["serve-d"]], C_LIKE),
    lang!("fsharp", "F#", ext ["fs", "fsi", "fsx", "fsscript"], files [], she [], SLASH, Some(("(*", "*)")), "F#", servers [&["fsautocomplete"]], NONE),
    lang!("vb", "Visual Basic", ext ["vb", "brs", "vbs", "bas", "vba"], files [], she [], Some("'"), None, "VBScript", servers [], NONE),
    lang!("groovy", "Groovy", ext ["groovy", "gvy", "gradle", "jenkinsfile", "nf"], files ["Jenkinsfile"], she ["groovy"], SLASH, CBLOCK, "Groovy", servers [], C_LIKE),
    lang!("tex", "TeX", ext ["sty", "cls", "bbx", "cbx"], files [], she [], Some("%"), None, "TeX", servers [&["texlab"]], NONE),
    lang!("latex", "LaTeX", ext ["tex", "ltx", "ctx"], files [], she [], Some("%"), None, "LaTeX", servers [&["texlab"]], NONE),
    lang!("bibtex", "BibTeX", ext ["bib"], files [], she [], Some("%"), None, "BibTeX", servers [&["texlab"]], NONE),
    lang!("diff", "Diff", ext ["diff", "patch", "rej"], files [], she [], None, None, "Diff", servers [], NONE),
    lang!("git-commit", "Git Commit Message", ext [], files ["COMMIT_EDITMSG", "MERGE_MSG", "TAG_EDITMSG"], she [], HASH, None, "Git Commit", servers [], NONE),
    lang!("git-rebase", "Git Rebase Message", ext [], files ["git-rebase-todo"], she [], HASH, None, "Git Rebase Todo", servers [], NONE),
    lang!("ignore", "Ignore", ext ["gitignore", "dockerignore", "npmignore", "eslintignore", "prettierignore", "vscodeignore"], files [".gitignore", ".dockerignore", ".npmignore", ".gitattributes", ".hgignore", "CODEOWNERS"], she [], HASH, None, "Git Ignore", servers [], NONE),
    lang!("properties", "Properties", ext ["env"], files [".env", ".env.local", ".env.example"], she [], HASH, None, "DotENV", servers [], NONE),
    lang!("graphql", "GraphQL", ext ["graphql", "gql", "graphqls"], files [], she [], HASH, None, "GraphQL", servers [], C_LIKE),
    lang!("proto", "Protocol Buffers", ext ["proto"], files [], she [], SLASH, CBLOCK, "Protocol Buffer", servers [&["buf", "beta", "lsp"]], C_LIKE),
    lang!("terraform", "Terraform", ext ["tf", "tfvars", "hcl"], files [], she [], HASH, CBLOCK, "Terraform", servers [&["terraform-ls", "serve"]], C_LIKE),
    lang!("nix", "Nix", ext ["nix"], files [], she [], HASH, CBLOCK, "Nix", servers [&["nil"], &["nixd"]], C_LIKE),
    lang!("vue", "Vue", ext ["vue"], files [], she [], None, XBLOCK, "Vue Component", servers [&["vue-language-server", "--stdio"]], NONE),
    lang!("svelte", "Svelte", ext ["svelte"], files [], she [], None, XBLOCK, "Svelte", servers [&["svelteserver", "--stdio"]], NONE),
    lang!("julia", "Julia", ext ["jl"], files [], she ["julia"], HASH, Some(("#=", "=#")), "Julia", servers [], NONE),
    lang!("fortran", "Fortran", ext ["f", "for", "f77", "f90", "f95", "f03", "f08"], files [], she [], Some("!"), None, "Fortran (Modern)", servers [&["fortls"]], NONE),
    lang!("pascal", "Pascal", ext ["pas", "p", "dpr", "lpr"], files [], she [], SLASH, Some(("{", "}")), "Pascal", servers [], NONE),
    lang!("ada", "Ada", ext ["adb", "ads", "ada"], files [], she [], DASH, None, "Ada", servers [], NONE),
    lang!("asm", "Assembly", ext ["asm", "s", "nasm", "S"], files [], she [], Some(";"), None, "Assembly (x86_64)", servers [], NONE),
    lang!("verilog", "Verilog", ext ["v", "vh", "sv", "svh"], files [], she [], SLASH, CBLOCK, "Verilog", servers [], NONE),
    lang!("vhdl", "VHDL", ext ["vhd", "vhdl"], files [], she [], DASH, None, "VHDL", servers [], NONE),
    lang!("glsl", "GLSL", ext ["glsl", "vert", "frag", "geom", "comp", "tesc", "tese", "vs", "fs", "gs"], files [], she [], SLASH, CBLOCK, "GLSL", servers [], C_LIKE),
    lang!("wgsl", "WGSL", ext ["wgsl"], files [], she [], SLASH, CBLOCK, "Rust", servers [], C_LIKE),
    lang!("csv", "CSV", ext ["csv", "tsv", "psv"], files [], she [], None, None, "Plain Text", servers [], NONE),
    lang!("restructuredtext", "reStructuredText", ext ["rst"], files [], she [], None, None, "reStructuredText", servers [], NONE),
    lang!("asciidoc", "AsciiDoc", ext ["adoc", "asciidoc", "asc"], files [], she [], SLASH, None, "AsciiDoc (Asciidoctor)", servers [], NONE),
    lang!("awk", "AWK", ext ["awk"], files [], she ["awk", "gawk", "mawk"], HASH, None, "AWK", servers [], C_LIKE),
    lang!("tcl", "Tcl", ext ["tcl", "tk"], files [], she ["tclsh", "wish"], HASH, None, "Tcl", servers [], C_LIKE),
    lang!("crystal", "Crystal", ext ["cr"], files [], she ["crystal"], HASH, None, "Crystal", servers [], NONE),
    lang!("gleam", "Gleam", ext ["gleam"], files [], she [], SLASH, None, "Rust", servers [&["gleam", "lsp"]], C_LIKE),
    lang!("solidity", "Solidity", ext ["sol"], files [], she [], SLASH, CBLOCK, "Solidity", servers [], C_LIKE),
    lang!("cuda-cpp", "CUDA C++", ext ["cu", "cuh"], files [], she [], SLASH, CBLOCK, "C++", servers [&["clangd"]], C_LIKE),
    lang!("meson", "Meson", ext ["meson"], files ["meson.build", "meson_options.txt", "meson.options"], she [], HASH, None, "Meson", servers [], NONE),
    lang!("ssh-config", "SSH Config", ext [], files ["ssh_config", "sshd_config", "config"], she [], HASH, None, "SSH Config", servers [], NONE),
    lang!("nginx", "Nginx", ext ["nginx"], files ["nginx.conf"], she [], HASH, None, "nginx", servers [], C_LIKE),
    lang!("log", "Log", ext [], files [], she [], None, None, "log", servers [], NONE),
    lang!("jinja", "Jinja", ext ["j2", "jinja", "jinja2"], files [], she [], None, Some(("{#", "#}")), "HTML (Jinja2)", servers [], NONE),
    lang!("handlebars", "Handlebars", ext ["handlebars", "hbs", "mustache"], files [], she [], None, Some(("{{!--", "--}}")), "Handlebars", servers [], NONE),
    lang!("pug", "Pug", ext ["pug", "jade"], files [], she [], SLASH, None, "Pug", servers [], NONE),
    lang!("coffeescript", "CoffeeScript", ext ["coffee", "cson", "iced"], files [], she ["coffee"], HASH, Some(("###", "###")), "CoffeeScript", servers [], NONE),
    lang!("elm", "Elm", ext ["elm"], files [], she [], DASH, Some(("{-", "-}")), "Elm", servers [&["elm-language-server"]], NONE),
    lang!("purescript", "PureScript", ext ["purs"], files [], she [], DASH, Some(("{-", "-}")), "PureScript", servers [], NONE),
    lang!("prolog", "Prolog", ext ["pro", "prolog"], files [], she [], Some("%"), CBLOCK, "Prolog", servers [], NONE),
    lang!("matlab", "MATLAB", ext ["mat", "matlab"], files [], she [], Some("%"), Some(("%{", "%}")), "MATLAB", servers [], NONE),
    lang!("cabal", "Cabal", ext ["cabal"], files [], she [], DASH, None, "Cabal", servers [], NONE),
    lang!("requirements", "Pip Requirements", ext [], files ["requirements.txt", "requirements-dev.txt", "constraints.txt"], she [], HASH, None, "requirements.txt", servers [], NONE),
    lang!("systemd", "systemd", ext [], files [], she [], HASH, None, "INI", servers [], NONE),
];

pub fn by_id(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.id == id)
}

pub fn plaintext() -> &'static Language {
    &LANGUAGES[0]
}

/// Language of a file from its name and first line.
pub fn detect(path: Option<&Path>, first_line: &str) -> &'static Language {
    if let Some(path) = path {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(l) = LANGUAGES
            .iter()
            .find(|l| l.filenames.iter().any(|f| f.eq_ignore_ascii_case(&name)))
        {
            return l;
        }
        // Longest matching extension wins (`js.map` before `map`).
        let lower = name.to_lowercase();
        let mut best: Option<(&Language, usize)> = None;
        for l in LANGUAGES {
            for e in l.extensions {
                let dotted = format!(".{}", e.to_lowercase());
                let hit = lower.ends_with(&dotted) || lower == e.to_lowercase();
                if hit && best.is_none_or(|(_, n)| dotted.len() > n) {
                    best = Some((l, dotted.len()));
                }
            }
        }
        if let Some((l, _)) = best {
            return l;
        }
        if lower.starts_with("dockerfile") {
            if let Some(l) = by_id("dockerfile") {
                return l;
            }
        }
        if lower.ends_with(".service") || lower.ends_with(".timer") {
            if let Some(l) = by_id("ini") {
                return l;
            }
        }
    }
    if let Some(rest) = first_line.strip_prefix("#!") {
        let mut words = rest.split_whitespace();
        let mut prog = words.next().unwrap_or("");
        if prog.ends_with("/env") {
            prog = words.find(|w| !w.starts_with('-')).unwrap_or("");
        }
        let prog = prog.rsplit('/').next().unwrap_or(prog);
        let base = prog.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if let Some(l) = LANGUAGES
            .iter()
            .find(|l| l.shebangs.iter().any(|s| *s == prog || *s == base))
        {
            return l;
        }
    }
    if first_line.starts_with("<?xml") {
        if let Some(l) = by_id("xml") {
            return l;
        }
    }
    if first_line
        .to_ascii_lowercase()
        .starts_with("<!doctype html")
    {
        if let Some(l) = by_id("html") {
            return l;
        }
    }
    plaintext()
}

/// Bracket pairs every language uses.
pub const BRACKETS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// Pairs that close themselves when the opening one is typed.
pub fn auto_close(lang: &str) -> &'static [(char, char)] {
    match lang {
        "plaintext" | "log" | "csv" => &[('(', ')'), ('[', ']'), ('{', '}')],
        "markdown" => &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('`', '`')],
        "rust" => &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"')],
        "html" | "xml" | "vue" | "svelte" => {
            &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')]
        }
        "lisp" | "clojure" => &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"')],
        "javascript" | "typescript" | "javascriptreact" | "typescriptreact" | "markdown-js" => &[
            ('(', ')'),
            ('[', ']'),
            ('{', '}'),
            ('"', '"'),
            ('\'', '\''),
            ('`', '`'),
        ],
        "shellscript" | "go" => &[
            ('(', ')'),
            ('[', ']'),
            ('{', '}'),
            ('"', '"'),
            ('\'', '\''),
            ('`', '`'),
        ],
        _ => &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn detects_by_name_extension_and_shebang() {
        let id = |p: &str, l: &str| detect(Some(&PathBuf::from(p)), l).id;
        assert_eq!(id("main.py", ""), "python");
        assert_eq!(id("lib.rs", ""), "rust");
        assert_eq!(id("Makefile", ""), "makefile");
        assert_eq!(id("app.component.tsx", ""), "typescriptreact");
        assert_eq!(id("script", "#!/usr/bin/env python3"), "python");
        assert_eq!(id("run", "#!/bin/bash"), "shellscript");
        assert_eq!(id("settings.json", ""), "jsonc");
        assert_eq!(id("x.unknown", ""), "plaintext");
    }
}
