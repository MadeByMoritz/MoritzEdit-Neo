// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! File operations, carried over from MoritzEdit's two-pane manager:
//! listing folders, copying, moving and deleting trees, the trash of the
//! freedesktop specification, sizes, permissions and times.

use std::ffi::CString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Size,
    Time,
    Ext,
}

impl Sort {
    pub fn parse(s: &str) -> Sort {
        match s {
            "size" => Sort::Size,
            "time" => Sort::Time,
            "ext" => Sort::Ext,
            _ => Sort::Name,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Size => "size",
            Sort::Time => "time",
            Sort::Ext => "ext",
        }
    }

    pub fn next(self) -> Sort {
        match self {
            Sort::Name => Sort::Size,
            Sort::Size => Sort::Time,
            Sort::Time => Sort::Ext,
            Sort::Ext => Sort::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => orbit_i18n::tr("nach Name"),
            Sort::Size => orbit_i18n::tr("nach Größe"),
            Sort::Time => orbit_i18n::tr("nach Datum"),
            Sort::Ext => orbit_i18n::tr("nach Endung"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub parent: bool,
    pub is_dir: bool,
    pub is_link: bool,
    pub broken: bool,
    pub exec: bool,
    pub size: u64,
    pub mtime: i64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub target: Option<String>,
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Read a folder: folders first, ".." on top unless at the root.
pub fn list_dir(dir: &Path, show_hidden: bool, sort: Sort) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let Ok(lmeta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let is_link = lmeta.file_type().is_symlink();
        let (meta, broken) = if is_link {
            match fs::metadata(&path) {
                Ok(m) => (m, false),
                Err(_) => (lmeta.clone(), true),
            }
        } else {
            (lmeta.clone(), false)
        };
        let is_dir = meta.is_dir();
        out.push(Entry {
            exec: !is_dir && meta.is_file() && meta.mode() & 0o111 != 0,
            size: meta.len(),
            mtime: meta.mtime(),
            mode: lmeta.mode(),
            uid: lmeta.uid(),
            gid: lmeta.gid(),
            target: is_link
                .then(|| {
                    fs::read_link(&path)
                        .ok()
                        .map(|l| l.to_string_lossy().into_owned())
                })
                .flatten(),
            name,
            parent: false,
            is_dir,
            is_link,
            broken,
        });
    }
    out.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let by_name = || {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.name.cmp(&b.name))
            };
            match sort {
                Sort::Name => by_name(),
                Sort::Size if !a.is_dir => b.size.cmp(&a.size).then_with(by_name),
                Sort::Time => b.mtime.cmp(&a.mtime).then_with(by_name),
                Sort::Ext if !a.is_dir => ext_of(&a.name).cmp(&ext_of(&b.name)).then_with(by_name),
                _ => by_name(),
            }
        })
    });
    if let Some(parent) = dir.parent() {
        let meta = fs::metadata(parent).ok();
        out.insert(
            0,
            Entry {
                name: "..".into(),
                parent: true,
                is_dir: true,
                is_link: false,
                broken: false,
                exec: false,
                size: 0,
                mtime: meta.as_ref().map_or(0, MetadataExt::mtime),
                mode: meta.as_ref().map_or(0o040755, MetadataExt::mode),
                uid: meta.as_ref().map_or(0, MetadataExt::uid),
                gid: meta.as_ref().map_or(0, MetadataExt::gid),
                target: None,
            },
        );
    }
    Ok(out)
}

/// Short size such as `12K` or `3,4M` (decimal point by language).
pub fn human_size(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    let s = if u == 0 || v >= 10.0 {
        format!("{:.0}{}", v, UNITS[u])
    } else {
        format!("{:.1}{}", v, UNITS[u])
    };
    if orbit_i18n::language() == orbit_i18n::Language::German {
        s.replace('.', ",")
    } else {
        s
    }
}

/// `1.234.567` or `1,234,567`.
pub fn grouped(n: u64) -> String {
    let sep = if orbit_i18n::language() == orbit_i18n::Language::German {
        '.'
    } else {
        ','
    };
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn perm_string(mode: u32) -> String {
    let kind = match mode & 0o170000 {
        0o040000 => 'd',
        0o120000 => 'l',
        0o020000 => 'c',
        0o060000 => 'b',
        0o010000 => 'p',
        0o140000 => 's',
        _ => '-',
    };
    let mut s = String::with_capacity(10);
    s.push(kind);
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (i, (bit, ch)) in bits.iter().enumerate() {
        let set = mode & bit != 0;
        let c = match i {
            2 if mode & 0o4000 != 0 => {
                if set {
                    's'
                } else {
                    'S'
                }
            }
            5 if mode & 0o2000 != 0 => {
                if set {
                    's'
                } else {
                    'S'
                }
            }
            8 if mode & 0o1000 != 0 => {
                if set {
                    't'
                } else {
                    'T'
                }
            }
            _ => {
                if set {
                    *ch
                } else {
                    '-'
                }
            }
        };
        s.push(c);
    }
    s
}

/// Local time as `2026-12-20 14:03`.
pub fn fmt_time(secs: i64) -> String {
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe {
        // SAFETY: libc::tm is plain data; all-zero is a valid value.
        std::mem::zeroed()
    };
    // SAFETY: both pointers are valid for the duration of the call.
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if !ok {
        return String::new();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

pub fn user_name(uid: u32) -> String {
    // SAFETY: getpwuid returns a pointer into static storage or null; we
    // copy the name out right away on this thread.
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() || (*pw).pw_name.is_null() {
            return uid.to_string();
        }
        std::ffi::CStr::from_ptr((*pw).pw_name)
            .to_string_lossy()
            .into_owned()
    }
}

pub fn group_name(gid: u32) -> String {
    // SAFETY: as for getpwuid.
    unsafe {
        let gr = libc::getgrgid(gid);
        if gr.is_null() || (*gr).gr_name.is_null() {
            return gid.to_string();
        }
        std::ffi::CStr::from_ptr((*gr).gr_name)
            .to_string_lossy()
            .into_owned()
    }
}

/// Free and total bytes of the file system holding `path`.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe {
        // SAFETY: plain data, filled by statvfs below.
        std::mem::zeroed()
    };
    // SAFETY: c is a valid C string, st a valid out pointer.
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let f = st.f_frsize as u64;
    Some((st.f_bavail as u64 * f, st.f_blocks as u64 * f))
}

/// A name a file may have: not empty, no slash, not `.` or `..`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains('\0') && name != "." && name != ".."
}

pub fn is_inside(inner: &Path, outer: &Path) -> bool {
    let (Ok(i), Ok(o)) = (fs::canonicalize(inner), fs::canonicalize(outer)) else {
        return false;
    };
    i.starts_with(o)
}

/// What to do when a target exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    Overwrite,
    Skip,
}

#[derive(Debug, Default)]
pub struct Report {
    pub done: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

impl Report {
    fn fail(&mut self, p: &Path, e: impl std::fmt::Display) {
        self.errors.push(format!("{}: {e}", p.display()));
    }
}

fn copy_file(src: &Path, dst: &Path, meta: &fs::Metadata) -> io::Result<()> {
    let mut input = fs::File::open(src)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dst)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        output.write_all(&buf[..n])?;
    }
    let _ = output.set_permissions(meta.permissions());
    if let Ok(t) = meta.modified() {
        let _ = output.set_modified(t);
    }
    Ok(())
}

/// Copy a file, link or whole folder from `src` to `dst`.
pub fn copy_tree(src: &Path, dst: &Path, policy: Conflict, r: &mut Report) {
    let meta = match fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => return r.fail(src, e),
    };
    let ft = meta.file_type();
    if ft.is_dir() {
        if is_inside(dst, src) && dst.exists() {
            return r.fail(dst, orbit_i18n::tr("Ziel liegt im Quellordner"));
        }
        if !dst.is_dir() {
            if let Err(e) = fs::create_dir(dst) {
                return r.fail(dst, e);
            }
        }
        match fs::read_dir(src) {
            Ok(items) => {
                for item in items.flatten() {
                    copy_tree(&item.path(), &dst.join(item.file_name()), policy, r);
                }
            }
            Err(e) => r.fail(src, e),
        }
        let _ = fs::set_permissions(dst, meta.permissions());
        r.done += 1;
        return;
    }
    if fs::symlink_metadata(dst).is_ok() {
        if dst.is_dir() {
            return r.fail(dst, orbit_i18n::tr("Ziel ist ein Ordner"));
        }
        if policy == Conflict::Skip {
            r.skipped += 1;
            return;
        }
    }
    let res = if ft.is_symlink() {
        fs::read_link(src).and_then(|target| {
            let _ = fs::remove_file(dst);
            std::os::unix::fs::symlink(&target, dst)
        })
    } else if ft.is_file() {
        copy_file(src, dst, &meta)
    } else {
        Err(io::Error::other(orbit_i18n::tr(
            "Sonderdatei, nicht kopiert",
        )))
    };
    match res {
        Ok(()) => r.done += 1,
        Err(e) => r.fail(src, e),
    }
}

pub fn delete_tree(path: &Path, r: &mut Report) {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return r.fail(path, e),
    };
    let res = if meta.is_dir() {
        match fs::read_dir(path) {
            Ok(items) => {
                for item in items.flatten() {
                    delete_tree(&item.path(), r);
                }
                fs::remove_dir(path)
            }
            Err(e) => Err(e),
        }
    } else {
        fs::remove_file(path)
    };
    match res {
        Ok(()) => r.done += 1,
        Err(e) => r.fail(path, e),
    }
}

/// Rename where possible, otherwise copy and delete.
pub fn move_tree(src: &Path, dst: &Path, policy: Conflict, r: &mut Report) {
    let exists = fs::symlink_metadata(dst).is_ok();
    if exists && policy == Conflict::Skip && !dst.is_dir() {
        r.skipped += 1;
        return;
    }
    if (!exists || !dst.is_dir()) && fs::rename(src, dst).is_ok() {
        r.done += 1;
        return;
    }
    let before = (r.errors.len(), r.skipped);
    copy_tree(src, dst, policy, r);
    if (r.errors.len(), r.skipped) == before {
        let done = r.done;
        delete_tree(src, r);
        r.done = done;
    }
}

/// Total size and file count of a tree.
pub fn tree_size(path: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for e in rd.flatten() {
                    stack.push(e.path());
                }
            }
        } else {
            bytes += meta.len();
            files += 1;
        }
    }
    (bytes, files)
}

/// The trash folder of the home file system.
fn trash_dir() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    data.join("Trash")
}

fn percent_encode(p: &Path) -> String {
    let mut s = String::new();
    for b in p.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                s.push(b as char)
            }
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

/// Move to the trash (freedesktop.org Trash specification).
pub fn trash(path: &Path) -> io::Result<()> {
    let abs = fs::canonicalize(path.parent().unwrap_or(Path::new("/")))
        .map(|p| p.join(path.file_name().unwrap_or_default()))
        .unwrap_or_else(|_| path.to_path_buf());
    let dir = trash_dir();
    let files = dir.join("files");
    let info = dir.join("info");
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;
    let base = abs
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let mut name = base.clone();
    let mut n = 1;
    let info_file = loop {
        let candidate = info.join(format!("{name}.trashinfo"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut f) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let t = fmt_time(now).replace(' ', "T");
                writeln!(
                    f,
                    "[Trash Info]\nPath={}\nDeletionDate={}:00",
                    percent_encode(&abs),
                    t
                )?;
                break candidate;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
                name = format!("{base}.{n}");
            }
            Err(e) => return Err(e),
        }
    };
    let target = files.join(&name);
    if fs::rename(&abs, &target).is_err() {
        // Other file system: copy into the trash, then delete.
        let mut r = Report::default();
        copy_tree(&abs, &target, Conflict::Overwrite, &mut r);
        if !r.errors.is_empty() {
            let _ = fs::remove_file(&info_file);
            return Err(io::Error::other(r.errors.join("; ")));
        }
        let mut d = Report::default();
        delete_tree(&abs, &mut d);
        if !d.errors.is_empty() {
            return Err(io::Error::other(d.errors.join("; ")));
        }
    }
    Ok(())
}

/// Change permission bits.
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// A free name like `name (2).txt` next to `dir/name`.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if fs::symlink_metadata(&p).is_err() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1.. {
        let candidate = dir.join(format!(
            "{stem} {}{ext}",
            orbit_i18n::trf("Kopie {n}", &[("n", &n)])
        ));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
    p
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mzneo-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn copy_move_delete() {
        let d = tmp("ops");
        fs::create_dir_all(d.join("a/sub")).unwrap();
        fs::write(d.join("a/one.txt"), "one").unwrap();
        fs::write(d.join("a/sub/two.txt"), "two").unwrap();
        let mut r = Report::default();
        copy_tree(&d.join("a"), &d.join("b"), Conflict::Overwrite, &mut r);
        assert!(r.errors.is_empty());
        assert_eq!(fs::read_to_string(d.join("b/sub/two.txt")).unwrap(), "two");
        move_tree(&d.join("b"), &d.join("c"), Conflict::Overwrite, &mut r);
        assert!(!d.join("b").exists());
        delete_tree(&d.join("c"), &mut r);
        assert!(!d.join("c").exists());
        assert!(r.errors.is_empty());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn formatting() {
        assert_eq!(perm_string(0o100644), "-rw-r--r--");
        assert_eq!(perm_string(0o040755), "drwxr-xr-x");
        assert_eq!(perm_string(0o041777), "drwxrwxrwt");
        assert!(valid_name("a.txt"));
        assert!(!valid_name("a/b"));
    }
}
