// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Git through the `git` program: status, staging, commits, branches,
//! remotes, file history and the base text for change marks.

use std::path::{Path, PathBuf};

use orbit_kit::wayland::Sender;

use super::{run_capture, Msg};

/// State of one file in the working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatus {
    pub path: PathBuf,
    /// Index (staged) letter: M A D R C U or ' '.
    pub index: char,
    /// Work tree letter: M D ? ! U or ' '.
    pub work: char,
    pub orig: Option<PathBuf>,
}

impl FileStatus {
    pub fn staged(&self) -> bool {
        self.index != ' ' && self.index != '?' && self.index != '!'
    }

    pub fn unstaged(&self) -> bool {
        self.work != ' '
    }

    pub fn conflict(&self) -> bool {
        self.index == 'U'
            || self.work == 'U'
            || (self.index == 'A' && self.work == 'A')
            || (self.index == 'D' && self.work == 'D')
    }

    /// Letter shown in the explorer and the SCM view.
    pub fn letter(&self) -> char {
        if self.conflict() {
            '!'
        } else if self.work == '?' {
            'U'
        } else if self.work != ' ' {
            self.work
        } else {
            self.index
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub root: Option<PathBuf>,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<FileStatus>,
    pub error: Option<String>,
    pub detached: bool,
}

/// What the workbench keeps about the repository.
#[derive(Debug, Clone, Default)]
pub struct GitState {
    pub status: Status,
    pub busy: Option<String>,
    pub branches: Vec<String>,
}

impl GitState {
    pub fn file(&self, path: &Path) -> Option<&FileStatus> {
        let root = self.status.root.as_ref()?;
        let rel = path.strip_prefix(root).ok()?;
        self.status.files.iter().find(|f| f.path == rel)
    }

    /// Status letter of a folder: the most important one inside it.
    pub fn folder_letter(&self, path: &Path) -> Option<char> {
        let root = self.status.root.as_ref()?;
        let rel = path.strip_prefix(root).ok()?;
        let mut best: Option<char> = None;
        for f in &self.status.files {
            if f.path.starts_with(rel) && f.work != '!' {
                let l = f.letter();
                best = Some(match (best, l) {
                    (Some('!'), _) | (_, '!') => '!',
                    (Some('M'), _) | (_, 'M') => 'M',
                    (_, l) => l,
                });
            }
        }
        best
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

/// Parse `git status --porcelain=v2 --branch -z`.
pub fn parse_status(root: &Path, text: &str) -> Status {
    let mut st = Status {
        root: Some(root.to_path_buf()),
        ..Status::default()
    };
    let mut parts = text.split('\0').peekable();
    while let Some(entry) = parts.next() {
        if entry.is_empty() {
            continue;
        }
        if let Some(rest) = entry.strip_prefix("# branch.head ") {
            st.detached = rest == "(detached)";
            st.branch = rest.to_owned();
        } else if let Some(rest) = entry.strip_prefix("# branch.upstream ") {
            st.upstream = Some(rest.to_owned());
        } else if let Some(rest) = entry.strip_prefix("# branch.ab ") {
            for w in rest.split_whitespace() {
                if let Some(n) = w.strip_prefix('+') {
                    st.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = w.strip_prefix('-') {
                    st.behind = n.parse().unwrap_or(0);
                }
            }
        } else if entry.starts_with("1 ") || entry.starts_with("2 ") {
            let renamed = entry.starts_with("2 ");
            let fields: Vec<&str> = entry.splitn(if renamed { 10 } else { 9 }, ' ').collect();
            let xy: Vec<char> = fields
                .get(1)
                .map(|s| s.chars().collect())
                .unwrap_or_default();
            let path = fields.last().copied().unwrap_or("");
            let orig = if renamed {
                parts.next().map(PathBuf::from)
            } else {
                None
            };
            let norm = |c: char| if c == '.' { ' ' } else { c };
            st.files.push(FileStatus {
                path: PathBuf::from(path),
                index: norm(xy.first().copied().unwrap_or('.')),
                work: norm(xy.get(1).copied().unwrap_or('.')),
                orig,
            });
        } else if entry.starts_with("u ") {
            let fields: Vec<&str> = entry.splitn(11, ' ').collect();
            st.files.push(FileStatus {
                path: PathBuf::from(fields.last().copied().unwrap_or("")),
                index: 'U',
                work: 'U',
                orig: None,
            });
        } else if let Some(p) = entry.strip_prefix("? ") {
            st.files.push(FileStatus {
                path: PathBuf::from(p),
                index: '?',
                work: '?',
                orig: None,
            });
        } else if let Some(p) = entry.strip_prefix("! ") {
            st.files.push(FileStatus {
                path: PathBuf::from(p),
                index: '!',
                work: '!',
                orig: None,
            });
        }
    }
    st
}

pub fn find_root(git: &str, folder: &Path) -> Option<PathBuf> {
    let (ok, out, _) =
        run_capture(git, &["rev-parse", "--show-toplevel"], Some(folder), None).ok()?;
    ok.then(|| PathBuf::from(out.trim()))
}

pub fn spawn_status(tx: Sender<Msg>, folder: PathBuf, git: String) {
    let git = if git.is_empty() {
        "git".to_owned()
    } else {
        git
    };
    std::thread::spawn(move || {
        let Some(root) = find_root(&git, &folder) else {
            tx.send(Msg::GitStatus(Status::default()));
            return;
        };
        let st = match run_capture(
            &git,
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
            ],
            Some(&root),
            None,
        ) {
            Ok((true, out, _)) => parse_status(&root, &out),
            Ok((false, _, err)) => Status {
                root: Some(root),
                error: Some(err.trim().to_owned()),
                ..Status::default()
            },
            Err(e) => Status {
                error: Some(e.to_string()),
                ..Status::default()
            },
        };
        tx.send(Msg::GitStatus(st));
    });
}

/// Run a git command in the background; the result arrives as GitDone.
pub fn spawn_op(
    tx: Sender<Msg>,
    git: String,
    root: PathBuf,
    op: String,
    args: Vec<String>,
    stdin: Option<String>,
) {
    let git = if git.is_empty() {
        "git".to_owned()
    } else {
        git
    };
    std::thread::spawn(move || {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (ok, output) = match run_capture(&git, &refs, Some(&root), stdin.as_deref()) {
            Ok((ok, out, err)) => (ok, format!("{out}{err}")),
            Err(e) => (false, e.to_string()),
        };
        tx.send(Msg::Output {
            channel: "Git".into(),
            text: format!("> git {}\n{}", args.join(" "), output),
        });
        tx.send(Msg::GitDone { op, ok, output });
    });
}

/// Text of a file in HEAD (for change marks and diffs).
pub fn spawn_base(tx: Sender<Msg>, git: String, root: PathBuf, path: PathBuf) {
    let git = if git.is_empty() {
        "git".to_owned()
    } else {
        git
    };
    std::thread::spawn(move || {
        let text = path.strip_prefix(&root).ok().and_then(|rel| {
            let spec = format!("HEAD:{}", rel.to_string_lossy());
            match run_capture(&git, &["show", &spec], Some(&root), None) {
                Ok((true, out, _)) => Some(out),
                _ => None,
            }
        });
        tx.send(Msg::GitBase { path, text });
    });
}

pub fn spawn_log(tx: Sender<Msg>, git: String, root: PathBuf, path: Option<PathBuf>) {
    let git = if git.is_empty() {
        "git".to_owned()
    } else {
        git
    };
    std::thread::spawn(move || {
        let mut args = vec![
            "log".to_owned(),
            "--max-count=200".to_owned(),
            "--date=short".to_owned(),
            "--pretty=format:%h%x1f%an%x1f%ad%x1f%s".to_owned(),
        ];
        if let Some(p) = &path {
            args.push("--follow".into());
            args.push("--".into());
            args.push(p.to_string_lossy().into_owned());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let entries = match run_capture(&git, &refs, Some(&root), None) {
            Ok((true, out, _)) => out
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split('\x1f').collect();
                    (f.len() == 4).then(|| LogEntry {
                        hash: f[0].into(),
                        author: f[1].into(),
                        date: f[2].into(),
                        subject: f[3].into(),
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        tx.send(Msg::GitLog { path, entries });
    });
}

pub fn spawn_branches(tx: Sender<Msg>, git: String, root: PathBuf) {
    let git = if git.is_empty() {
        "git".to_owned()
    } else {
        git
    };
    std::thread::spawn(move || {
        let list = match run_capture(
            &git,
            &["branch", "--all", "--format=%(refname:short)"],
            Some(&root),
            None,
        ) {
            Ok((true, out, _)) => out
                .lines()
                .map(str::to_owned)
                .filter(|l| !l.ends_with("/HEAD"))
                .collect(),
            _ => Vec::new(),
        };
        tx.send(Msg::GitBranches(list));
    });
}

/// Change marks of `current` against `base`, per line range.
pub fn line_marks(base: &str, current: &str) -> Vec<(usize, usize, crate::wb::GitMark)> {
    use crate::wb::GitMark;
    use similar::{DiffOp, TextDiff};
    let diff = TextDiff::configure()
        .timeout(std::time::Duration::from_millis(200))
        .diff_lines(base, current);
    let mut out = Vec::new();
    for op in diff.ops() {
        match *op {
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                out.push((new_index, new_index + new_len - 1, GitMark::Added));
            }
            DiffOp::Delete { new_index, .. } => {
                out.push((
                    new_index.saturating_sub(1),
                    new_index.saturating_sub(1),
                    GitMark::Deleted,
                ));
            }
            DiffOp::Replace {
                new_index, new_len, ..
            } => {
                out.push((new_index, new_index + new_len.max(1) - 1, GitMark::Modified));
            }
            DiffOp::Equal { .. } => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_v2() {
        let text = "# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\x001 .M N... 100644 100644 100644 aaa bbb src/main.rs\0? new.txt\0";
        let st = parse_status(Path::new("/r"), text);
        assert_eq!(st.branch, "main");
        assert_eq!((st.ahead, st.behind), (2, 1));
        assert_eq!(st.files.len(), 2);
        assert_eq!(st.files[0].letter(), 'M');
        assert_eq!(st.files[1].letter(), 'U');
    }

    #[test]
    fn marks() {
        let m = line_marks("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!(m.len(), 2);
    }
}
