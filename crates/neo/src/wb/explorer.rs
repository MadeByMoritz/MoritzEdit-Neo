// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The file tree of the explorer.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::settings::Settings;
use crate::wb::field::LineInput;

#[derive(Debug, Clone)]
pub struct Row {
    pub path: PathBuf,
    /// Shown name; compact folders join several names with "/".
    pub label: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
    pub is_root: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    NewFile,
    NewFolder,
    Rename,
}

#[derive(Debug, Clone)]
pub struct InlineEdit {
    pub kind: EditKind,
    /// Folder for new items, the item itself for renames.
    pub path: PathBuf,
    pub input: LineInput,
}

/// Sections of the explorer view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    OpenEditors,
    Folders,
    Outline,
    Timeline,
}

#[derive(Default)]
pub struct Explorer {
    pub roots: Vec<PathBuf>,
    pub expanded: HashSet<PathBuf>,
    pub rows: Vec<Row>,
    pub selected: Vec<PathBuf>,
    pub focus: usize,
    pub scroll: f32,
    pub edit: Option<InlineEdit>,
    pub clipboard: Option<(Vec<PathBuf>, bool)>,
    listing: HashMap<PathBuf, Vec<(String, bool)>>,
    exclude: Option<GlobSet>,
    pub compact: bool,
    pub sort: String,
    pub collapsed: HashSet<u8>,
    pub outline_scroll: f32,
    pub timeline_scroll: f32,
    pub open_scroll: f32,
    pub drop_target: Option<PathBuf>,
    pub drag_from: Option<(PathBuf, orbit_kit::geom::Point)>,
    pub hide_ignored: bool,
}

impl Explorer {
    pub fn set_roots(&mut self, roots: &[PathBuf], settings: &Settings) {
        self.roots = roots.to_vec();
        for r in roots {
            self.expanded.insert(r.clone());
        }
        let mut b = GlobSetBuilder::new();
        for p in settings.globs("files.exclude") {
            if let Ok(g) = Glob::new(&p) {
                b.add(g);
            }
            if let Ok(g) = Glob::new(&format!("{p}/**")) {
                b.add(g);
            }
        }
        self.exclude = b.build().ok();
        self.compact = settings.bool("explorer.compactFolders");
        self.sort = settings.str("explorer.sortOrder");
        self.listing.clear();
        self.rebuild();
    }

    pub fn section_collapsed(&self, s: Section) -> bool {
        self.collapsed.contains(&(s as u8))
    }

    pub fn toggle_section(&mut self, s: Section) {
        if !self.collapsed.remove(&(s as u8)) {
            self.collapsed.insert(s as u8);
        }
    }

    fn excluded(&self, root: &Path, path: &Path) -> bool {
        let rel = path.strip_prefix(root).unwrap_or(path);
        self.exclude.as_ref().is_some_and(|g| g.is_match(rel))
    }

    fn list(&mut self, dir: &Path) -> Vec<(String, bool)> {
        if let Some(l) = self.listing.get(dir) {
            return l.clone();
        }
        let mut items: Vec<(String, bool, i64)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let meta = std::fs::metadata(e.path()).ok();
                let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
                let mtime = meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                items.push((name, is_dir, mtime));
            }
        }
        let ext = |n: &str| {
            n.rsplit_once('.')
                .map(|(_, e)| e.to_lowercase())
                .unwrap_or_default()
        };
        let key = |n: &str| n.to_lowercase();
        match self.sort.as_str() {
            "mixed" => items.sort_by(|a, b| key(&a.0).cmp(&key(&b.0))),
            "filesFirst" => items.sort_by(|a, b| a.1.cmp(&b.1).then(key(&a.0).cmp(&key(&b.0)))),
            "type" => items.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then(ext(&a.0).cmp(&ext(&b.0)))
                    .then(key(&a.0).cmp(&key(&b.0)))
            }),
            "modified" => items.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2))),
            _ => items.sort_by(|a, b| b.1.cmp(&a.1).then(key(&a.0).cmp(&key(&b.0)))),
        }
        let out: Vec<(String, bool)> = items.into_iter().map(|(n, d, _)| (n, d)).collect();
        self.listing.insert(dir.to_path_buf(), out.clone());
        out
    }

    /// Forget listings of folders that changed.
    pub fn invalidate(&mut self, paths: &[PathBuf]) {
        for p in paths {
            self.listing.remove(p);
            if let Some(parent) = p.parent() {
                self.listing.remove(parent);
            }
        }
        self.rebuild();
    }

    pub fn reload(&mut self) {
        self.listing.clear();
        self.rebuild();
    }

    pub fn rebuild(&mut self) {
        let mut rows = Vec::new();
        let roots = self.roots.clone();
        let multi = roots.len() > 1;
        for root in &roots {
            if multi {
                let expanded = self.expanded.contains(root);
                rows.push(Row {
                    path: root.clone(),
                    label: root
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    depth: 0,
                    is_dir: true,
                    expanded,
                    is_root: true,
                });
                if !expanded {
                    continue;
                }
            }
            self.add_children(root, root, usize::from(multi), &mut rows);
        }
        self.rows = rows;
        self.focus = self.focus.min(self.rows.len().saturating_sub(1));
    }

    fn add_children(&mut self, root: &Path, dir: &Path, depth: usize, rows: &mut Vec<Row>) {
        for (name, is_dir) in self.list(dir) {
            let path = dir.join(&name);
            if self.excluded(root, &path) {
                continue;
            }
            if is_dir {
                // Compact chains of single folders into one row.
                let mut label = name.clone();
                let mut p = path.clone();
                if self.compact {
                    loop {
                        let kids = self.list(&p);
                        let visible: Vec<&(String, bool)> = kids
                            .iter()
                            .filter(|(n, _)| !self.excluded(root, &p.join(n)))
                            .collect();
                        if visible.len() == 1 && visible[0].1 {
                            let n = visible[0].0.clone();
                            p = p.join(&n);
                            label.push('/');
                            label.push_str(&n);
                        } else {
                            break;
                        }
                    }
                }
                let expanded = self.expanded.contains(&p);
                rows.push(Row {
                    path: p.clone(),
                    label,
                    depth,
                    is_dir: true,
                    expanded,
                    is_root: false,
                });
                if expanded {
                    self.add_children(root, &p, depth + 1, rows);
                }
            } else {
                rows.push(Row {
                    path,
                    label: name,
                    depth,
                    is_dir: false,
                    expanded: false,
                    is_root: false,
                });
            }
        }
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
        }
        self.rebuild();
    }

    pub fn collapse_all(&mut self) {
        let roots: HashSet<PathBuf> = self.roots.iter().cloned().collect();
        self.expanded.retain(|p| roots.contains(p));
        self.rebuild();
    }

    /// Expand the parents of `path` and select it.
    pub fn reveal(&mut self, path: &Path) -> Option<usize> {
        let root = self.roots.iter().find(|r| path.starts_with(r))?.clone();
        let mut p = path.parent();
        while let Some(d) = p {
            if !d.starts_with(&root) {
                break;
            }
            self.expanded.insert(d.to_path_buf());
            p = d.parent();
        }
        self.rebuild();
        let i = self.rows.iter().position(|r| r.path == path)?;
        self.focus = i;
        self.selected = vec![path.to_path_buf()];
        Some(i)
    }

    /// Folder for new files: the selected folder or the folder of the
    /// selected file.
    pub fn target_dir(&self) -> Option<PathBuf> {
        let row = self.rows.get(self.focus);
        match row {
            Some(r) if r.is_dir => Some(r.path.clone()),
            Some(r) => r.path.parent().map(Path::to_path_buf),
            None => self.roots.first().cloned(),
        }
    }

    pub fn focused(&self) -> Option<&Row> {
        self.rows.get(self.focus)
    }

    /// Selected paths, or the focused row.
    pub fn selection(&self) -> Vec<PathBuf> {
        if self.selected.is_empty() {
            self.focused()
                .map(|r| vec![r.path.clone()])
                .unwrap_or_default()
        } else {
            self.selected.clone()
        }
    }
}
