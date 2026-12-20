// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Tasks as in VS Code: `.vscode/tasks.json` plus tasks found in
//! Makefiles, Cargo.toml, package.json and for the open Python file. A
//! task runs in a terminal of the panel.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub label: String,
    pub command: String,
    pub cwd: Option<PathBuf>,
    /// "build", "test" or empty.
    pub group: String,
    pub is_default: bool,
    pub source: String,
    pub env: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum Event {
    Finished { terminal: u64, code: Option<i32> },
}

#[derive(Debug, Default)]
pub struct Tasks {
    pub last: Option<Task>,
    pub history: Vec<String>,
}

impl Tasks {
    pub fn tick(&mut self) {}
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_alphanumeric() || "-_./=:@%+,".contains(c))
        && !s.is_empty()
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Substitute VS Code variables like `${workspaceFolder}` and `${file}`.
pub fn substitute(s: &str, folder: Option<&Path>, file: Option<&Path>) -> String {
    let mut out = s.to_owned();
    let folder_s = folder
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_s = file
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = file
        .and_then(|f| f.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = file
        .and_then(|f| f.file_stem())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = file
        .and_then(|f| f.parent())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = file
        .and_then(|f| f.extension())
        .map(|n| format!(".{}", n.to_string_lossy()))
        .unwrap_or_default();
    let rel = match (file, folder) {
        (Some(f), Some(d)) => f
            .strip_prefix(d)
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or(file_s.clone()),
        _ => file_s.clone(),
    };
    let name = folder
        .and_then(|f| f.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for (k, v) in [
        ("${workspaceFolder}", folder_s.as_str()),
        ("${workspaceRoot}", folder_s.as_str()),
        ("${workspaceFolderBasename}", name.as_str()),
        ("${file}", file_s.as_str()),
        ("${relativeFile}", rel.as_str()),
        ("${fileBasename}", base.as_str()),
        ("${fileBasenameNoExtension}", stem.as_str()),
        ("${fileDirname}", dir.as_str()),
        ("${fileExtname}", ext.as_str()),
        ("${cwd}", folder_s.as_str()),
        ("${pathSeparator}", "/"),
    ] {
        out = out.replace(k, v);
    }
    // ${env:NAME}
    while let Some(i) = out.find("${env:") {
        let Some(j) = out[i..].find('}') else {
            break;
        };
        let name = out[i + 6..i + j].to_owned();
        let val = std::env::var(&name).unwrap_or_default();
        out.replace_range(i..i + j + 1, &val);
    }
    out
}

/// Tasks of `.vscode/tasks.json`.
pub fn from_json(folder: &Path, file: Option<&Path>) -> Vec<Task> {
    let Ok(text) = std::fs::read_to_string(folder.join(".vscode/tasks.json")) else {
        return Vec::new();
    };
    let Ok(v) = crate::settings::parse_jsonc(&text) else {
        return Vec::new();
    };
    let Some(list) = v.get("tasks").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for t in list {
        let linux = t.get("linux");
        let get = |k: &str| linux.and_then(|l| l.get(k)).or_else(|| t.get(k));
        let Some(command) = get("command").and_then(Value::as_str) else {
            continue;
        };
        let mut cmd = substitute(command, Some(folder), file);
        if let Some(args) = get("args").and_then(Value::as_array) {
            for a in args {
                let s = a
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| a.get("value").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_default();
                cmd.push(' ');
                cmd.push_str(&shell_quote(&substitute(&s, Some(folder), file)));
            }
        }
        let label = t
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(command)
            .to_owned();
        let (group, is_default) = match t.get("group") {
            Some(Value::String(g)) => (g.clone(), false),
            Some(Value::Object(o)) => (
                o.get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                o.get("isDefault").and_then(Value::as_bool).unwrap_or(false),
            ),
            _ => (String::new(), false),
        };
        let cwd = get("options")
            .and_then(|o| o.get("cwd"))
            .and_then(Value::as_str)
            .map(|c| PathBuf::from(substitute(c, Some(folder), file)));
        let env = get("options")
            .and_then(|o| o.get("env"))
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            substitute(v.as_str().unwrap_or(""), Some(folder), file),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Task {
            label,
            command: cmd,
            cwd,
            group,
            is_default,
            source: "tasks.json".into(),
            env,
        });
    }
    out
}

/// Tasks found in the project files.
pub fn detect(folder: &Path, file: Option<&Path>, python: &str) -> Vec<Task> {
    let mut out = Vec::new();
    let mut add = |label: String, command: String, group: &str, source: &str| {
        out.push(Task {
            label,
            command,
            cwd: Some(folder.to_path_buf()),
            group: group.to_owned(),
            is_default: false,
            source: source.to_owned(),
            env: Vec::new(),
        });
    };
    if folder.join("Cargo.toml").is_file() {
        add("cargo build".into(), "cargo build".into(), "build", "Cargo");
        add("cargo run".into(), "cargo run".into(), "", "Cargo");
        add("cargo test".into(), "cargo test".into(), "test", "Cargo");
        add("cargo check".into(), "cargo check".into(), "build", "Cargo");
        add("cargo clippy".into(), "cargo clippy".into(), "", "Cargo");
        add(
            "cargo build --release".into(),
            "cargo build --release".into(),
            "build",
            "Cargo",
        );
    }
    for mk in ["Makefile", "makefile", "GNUmakefile"] {
        if let Ok(text) = std::fs::read_to_string(folder.join(mk)) {
            for line in text.lines() {
                if let Some((target, _)) = line.split_once(':') {
                    let t = target.trim();
                    if !t.is_empty()
                        && !line.starts_with('\t')
                        && !t.starts_with('.')
                        && !t.contains(['$', ' ', '%', '='])
                        && !line.contains(":=")
                    {
                        let group = if t == "all" || t == "build" {
                            "build"
                        } else if t == "test" || t == "check" {
                            "test"
                        } else {
                            ""
                        };
                        add(format!("make {t}"), format!("make {t}"), group, "Make");
                    }
                }
            }
            break;
        }
    }
    if let Ok(text) = std::fs::read_to_string(folder.join("package.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let runner = if folder.join("pnpm-lock.yaml").is_file() {
                "pnpm"
            } else if folder.join("yarn.lock").is_file() {
                "yarn"
            } else if folder.join("bun.lockb").is_file() {
                "bun"
            } else {
                "npm"
            };
            if let Some(scripts) = v.get("scripts").and_then(Value::as_object) {
                for name in scripts.keys() {
                    let group = if name == "build" {
                        "build"
                    } else if name == "test" {
                        "test"
                    } else {
                        ""
                    };
                    add(
                        format!("{runner}: {name}"),
                        format!("{runner} run {name}"),
                        group,
                        "npm",
                    );
                }
            }
        }
    }
    if folder.join("meson.build").is_file() {
        add(
            "meson compile".into(),
            "meson compile -C build".into(),
            "build",
            "Meson",
        );
    }
    if folder.join("CMakeLists.txt").is_file() {
        add(
            "cmake build".into(),
            "cmake -S . -B build && cmake --build build".into(),
            "build",
            "CMake",
        );
    }
    if folder.join("go.mod").is_file() {
        add("go build".into(), "go build ./...".into(), "build", "Go");
        add("go test".into(), "go test ./...".into(), "test", "Go");
    }
    if folder.join("pyproject.toml").is_file() || folder.join("pytest.ini").is_file() {
        add(
            "pytest".into(),
            format!("{python} -m pytest"),
            "test",
            "Python",
        );
    }
    if let Some(f) = file {
        if let Some(cmd) = run_command_for(f, python) {
            add(
                orbit_i18n::tr("Aktive Datei ausführen").to_owned(),
                cmd,
                "",
                "MoritzEdit",
            );
        }
    }
    out
}

/// How to run a single file (F5 without launch.json, "Run Active File").
pub fn run_command_for(f: &Path, python: &str) -> Option<String> {
    let q = shell_quote(&f.to_string_lossy());
    let stem = f
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = f
        .parent()
        .map(|d| shell_quote(&d.to_string_lossy()))
        .unwrap_or_default();
    let out = format!("/tmp/mzneo-{}", shell_quote(&stem));
    let ext = f.extension()?.to_string_lossy().to_lowercase();
    Some(match ext.as_str() {
        "py" | "pyw" => format!("{python} {q}"),
        "sh" | "bash" => format!("bash {q}"),
        "zsh" => format!("zsh {q}"),
        "fish" => format!("fish {q}"),
        "js" | "mjs" | "cjs" => format!("node {q}"),
        "ts" => format!("npx tsx {q}"),
        "rb" => format!("ruby {q}"),
        "pl" => format!("perl {q}"),
        "php" => format!("php {q}"),
        "lua" => format!("lua {q}"),
        "r" => format!("Rscript {q}"),
        "jl" => format!("julia {q}"),
        "go" => format!("go run {q}"),
        "rs" => format!("rustc -o {out} {q} && {out}"),
        "c" => format!("cc -Wall -g -o {out} {q} -lm && {out}"),
        "cpp" | "cc" | "cxx" => format!("c++ -Wall -g -o {out} {q} && {out}"),
        "java" => format!("cd {dir} && java {q}"),
        "kt" => format!("kotlinc {q} -include-runtime -d {out}.jar && java -jar {out}.jar"),
        "swift" => format!("swift {q}"),
        "dart" => format!("dart run {q}"),
        "hs" => format!("runghc {q}"),
        "zig" => format!("zig run {q}"),
        "nim" => format!("nim r {q}"),
        "cs" => format!("dotnet run {q}"),
        "ex" | "exs" => format!("elixir {q}"),
        "erl" => format!("escript {q}"),
        "scala" => format!("scala {q}"),
        "groovy" => format!("groovy {q}"),
        "tcl" => format!("tclsh {q}"),
        "awk" => format!("awk -f {q}"),
        "ps1" => format!("pwsh {q}"),
        "html" | "htm" => format!("xdg-open {q}"),
        "md" => return None,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables() {
        let s = substitute(
            "${workspaceFolder}/x ${fileBasenameNoExtension}${fileExtname}",
            Some(Path::new("/w")),
            Some(Path::new("/w/src/a.py")),
        );
        assert_eq!(s, "/w/x a.py");
    }

    #[test]
    fn run_python() {
        assert_eq!(
            run_command_for(Path::new("/x/a b.py"), "python3").as_deref(),
            Some("python3 '/x/a b.py'")
        );
    }
}
