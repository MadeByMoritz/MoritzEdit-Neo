// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Watches the open folders and reports changed paths in batches.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use orbit_kit::wayland::Sender;

use super::Msg;

/// The running watcher; replacing it stops the old one.
static CURRENT: OnceLock<Mutex<Option<notify::RecommendedWatcher>>> = OnceLock::new();

const SKIP: [&str; 4] = ["/.git/objects", "/node_modules/", "/target/", "/.git/logs"];

pub fn start(tx: Sender<Msg>, folders: Vec<PathBuf>) {
    let (etx, erx) = mpsc::channel::<PathBuf>();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            for p in ev.paths {
                let s = p.to_string_lossy();
                if SKIP.iter().any(|k| s.contains(k))
                    && !s.ends_with(".git/index")
                    && !s.ends_with(".git/HEAD")
                {
                    continue;
                }
                let _ = etx.send(p);
            }
        }
    });
    let mut watcher = match watcher {
        Ok(w) => w,
        Err(e) => {
            tracing::warn!("cannot watch files: {e}");
            return;
        }
    };
    for f in &folders {
        if let Err(e) = watcher.watch(f, RecursiveMode::Recursive) {
            tracing::warn!("cannot watch {}: {e}", f.display());
        }
    }
    let slot = CURRENT.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = slot.lock() {
        *g = Some(watcher);
    }
    std::thread::spawn(move || loop {
        let Ok(first) = erx.recv() else {
            return;
        };
        let mut batch = BTreeSet::new();
        batch.insert(first);
        std::thread::sleep(Duration::from_millis(150));
        while let Ok(p) = erx.try_recv() {
            batch.insert(p);
        }
        if !tx.send(Msg::FsChanged(batch.into_iter().collect())) {
            return;
        }
    });
}
