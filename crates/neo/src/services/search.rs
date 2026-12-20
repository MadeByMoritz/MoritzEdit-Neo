// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Search across the files of the workspace, and the file list for quick
//! open. Both walk the folders honouring `.gitignore` and the exclude
//! settings.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use globset::{Glob, GlobSet, GlobSetBuilder};
use orbit_kit::wayland::Sender;
use regex::Regex;

use super::Msg;

#[derive(Debug, Clone)]
pub struct Match {
    pub line: usize,
    /// Char columns of the match in the line.
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug)]
pub enum Event {
    File {
        generation: u64,
        path: PathBuf,
        matches: Vec<Match>,
    },
    Done {
        generation: u64,
        files: usize,
        limited: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Query {
    pub generation: u64,
    pub folders: Vec<PathBuf>,
    pub re: Regex,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub use_ignore: bool,
    pub follow: bool,
    pub max: usize,
}

/// Generation of the newest search; older ones stop early.
pub static CURRENT: AtomicU64 = AtomicU64::new(0);

fn globset(patterns: &[String]) -> Option<GlobSet> {
    if patterns.is_empty() {
        return None;
    }
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        // "src" means the folder and everything in it, like VS Code.
        let pats = if p.contains('*') || p.contains('/') {
            vec![p.to_owned(), format!("{p}/**")]
        } else {
            vec![format!("**/{p}"), format!("**/{p}/**")]
        };
        for q in pats {
            if let Ok(g) = Glob::new(&q) {
                b.add(g);
            }
        }
    }
    b.build().ok()
}

fn walker(folders: &[PathBuf], use_ignore: bool, follow: bool) -> Option<ignore::Walk> {
    let first = folders.first()?;
    let mut b = ignore::WalkBuilder::new(first);
    for f in &folders[1..] {
        b.add(f);
    }
    b.hidden(false)
        .git_ignore(use_ignore)
        .git_global(use_ignore)
        .git_exclude(use_ignore)
        .ignore(use_ignore)
        .parents(use_ignore)
        .follow_links(follow)
        .filter_entry(|e| e.file_name() != ".git");
    Some(b.build())
}

fn rel<'a>(folders: &[PathBuf], p: &'a Path) -> &'a Path {
    folders
        .iter()
        .find_map(|f| p.strip_prefix(f).ok())
        .unwrap_or(p)
}

pub fn spawn(tx: Sender<Msg>, q: Query) {
    CURRENT.store(q.generation, Ordering::SeqCst);
    std::thread::spawn(move || {
        let include = globset(&q.include);
        let exclude = globset(&q.exclude);
        let mut files = 0;
        let mut total = 0;
        let mut limited = false;
        if let Some(walk) = walker(&q.folders, q.use_ignore, q.follow) {
            for entry in walk.flatten() {
                if CURRENT.load(Ordering::SeqCst) != q.generation {
                    return;
                }
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    continue;
                }
                let path = entry.path();
                let r = rel(&q.folders, path);
                if exclude.as_ref().is_some_and(|g| g.is_match(r)) {
                    continue;
                }
                if include.as_ref().is_some_and(|g| !g.is_match(r)) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.len() > 20 * 1024 * 1024 {
                    continue;
                }
                let Ok(bytes) = std::fs::read(path) else {
                    continue;
                };
                if bytes.iter().take(8000).any(|b| *b == 0) {
                    continue;
                }
                let text = String::from_utf8_lossy(&bytes);
                let mut matches = Vec::new();
                for (i, line) in text.lines().enumerate() {
                    for m in q.re.find_iter(line) {
                        if m.start() == m.end() {
                            continue;
                        }
                        let start = line[..m.start()].chars().count();
                        let end = start + m.as_str().chars().count();
                        let shown: String = line.chars().take(400).collect();
                        matches.push(Match {
                            line: i,
                            start,
                            end,
                            text: shown,
                        });
                        total += 1;
                        if total >= q.max {
                            break;
                        }
                    }
                    if total >= q.max {
                        break;
                    }
                }
                if !matches.is_empty() {
                    files += 1;
                    if !tx.send(Msg::Search(Event::File {
                        generation: q.generation,
                        path: path.to_path_buf(),
                        matches,
                    })) {
                        return;
                    }
                }
                if total >= q.max {
                    limited = true;
                    break;
                }
            }
        }
        tx.send(Msg::Search(Event::Done {
            generation: q.generation,
            files,
            limited,
        }));
    });
}

/// All files of the workspace for quick open.
pub fn spawn_files(tx: Sender<Msg>, generation: u64, folders: Vec<PathBuf>, exclude: Vec<String>) {
    let exclude = Arc::new(globset(&exclude));
    std::thread::spawn(move || {
        let mut files = Vec::new();
        if let Some(walk) = walker(&folders, true, true) {
            for entry in walk.flatten() {
                if entry.file_type().is_some_and(|t| t.is_file()) {
                    let p = entry.path();
                    if exclude
                        .as_ref()
                        .as_ref()
                        .is_some_and(|g| g.is_match(rel(&folders, p)))
                    {
                        continue;
                    }
                    files.push(p.to_path_buf());
                    if files.len() >= 200_000 {
                        break;
                    }
                }
            }
        }
        tx.send(Msg::QuickFiles { generation, files });
    });
}

/// Replace all matches in a file on disk.
pub fn replace_in_file(
    path: &Path,
    re: &Regex,
    with: &str,
    regex_mode: bool,
) -> std::io::Result<usize> {
    let bytes = std::fs::read(path)?;
    let (text, enc, bom) = crate::text::buffer::decode(&bytes);
    let mut n = 0;
    let out = re.replace_all(&text, |caps: &regex::Captures<'_>| {
        n += 1;
        if regex_mode {
            let mut s = String::new();
            caps.expand(with, &mut s);
            s
        } else {
            with.to_owned()
        }
    });
    if n > 0 {
        let data = crate::text::buffer::encode(&out, enc, bom);
        crate::text::buffer::write_atomic(path, &data)?;
    }
    Ok(n)
}
