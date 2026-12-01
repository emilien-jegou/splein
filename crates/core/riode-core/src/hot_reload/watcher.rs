// Responsibility: Interacts with platform filesystem APIs to detect modified and created files.

use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use tracing::instrument;

pub struct FileWatcher {
    watcher: Option<RecommendedWatcher>,
    rx: Receiver<notify::Result<notify::Event>>,
    watched: Vec<PathBuf>,
    pending: Vec<PathBuf>,
}

impl FileWatcher {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let watcher = RecommendedWatcher::new(
            move |res| {
                drop(tx.send(res));
            },
            Config::default(),
        )
        .map_err(|e| tracing::warn!("riode: hot-reload watcher unavailable ({e})"))
        .ok();
        Self {
            watcher,
            rx,
            watched: Vec::new(),
            pending: Vec::new(),
        }
    }

    #[instrument(skip_all, fields(path = %path.as_ref().display()))]
    pub fn watch(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref().to_path_buf();
        if !path.exists() {
            if !self.pending.contains(&path) {
                self.pending.push(path);
            }
            return;
        }
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        let mode = if path.is_dir() {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        match watcher.watch(&path, mode) {
            Ok(()) => {
                if !self.watched.contains(&path) {
                    self.watched.push(path.clone());
                }
                self.pending.retain(|pending| pending != &path);
            }
            Err(e) => tracing::warn!("riode: cannot watch {} ({e})", path.display()),
        }
    }

    pub fn poll_changed(&mut self) -> Vec<PathBuf> {
        self.retry_pending();
        let mut out = Vec::new();
        let events: Vec<_> = self.rx.try_iter().collect();
        for res in events {
            let event = match res {
                Ok(ev) => ev,
                Err(e) => {
                    tracing::warn!("riode: watcher event error ({e})");
                    continue;
                }
            };
            let removed = matches!(&event.kind, EventKind::Remove(_));
            if !removed
                && !matches!(&event.kind, EventKind::Modify(_) | EventKind::Create(_))
            {
                continue;
            }
            for path in event.paths {
                let canon = canonicalize_best_effort(&path);
                if removed {
                    self.unwatch_path(&canon);
                    if !self.pending.contains(&canon) {
                        self.pending.push(canon.clone());
                    }
                }
                if !out.contains(&canon) {
                    out.push(canon);
                }
            }
        }
        out
    }

    fn retry_pending(&mut self) {
        let ready: Vec<_> = self
            .pending
            .iter()
            .filter(|path| path.exists())
            .cloned()
            .collect();
        self.pending.retain(|path| !ready.contains(path));
        for path in ready {
            self.watch(path);
        }
    }

    fn unwatch_path(&mut self, path: &Path) {
        let removed: Vec<_> = self
            .watched
            .iter()
            .filter(|watched| paths_match(path, watched))
            .cloned()
            .collect();
        if let Some(watcher) = self.watcher.as_mut() {
            for watched in &removed {
                if let Err(error) = watcher.unwatch(watched) {
                    tracing::debug!("riode: cannot unwatch {} ({error})", watched.display());
                }
            }
        }
        self.watched.retain(|watched| !removed.contains(watched));
    }
}

impl Default for FileWatcher {
    fn default() -> Self {
        Self::new()
    }
}

pub fn paths_match(changed: &Path, registered: &Path) -> bool {
    changed == registered
        || canonicalize_best_effort(changed) == canonicalize_best_effort(registered)
}

/// Whether a watcher event is an actual build trigger.
///
/// The authority is the depinfo-derived source set: once an image has loaded
/// and the set is populated, only those paths (plus manifests) trigger — the
/// watch is *recursive over the whole root* and cargo's own outputs under
/// `target/` would otherwise count as "sources changed" and loop the build
/// for as long as the build itself writes anything. Before the first load,
/// no depinfo exists, so hits pass (the initial build is driven regardless;
/// the dirty flag is honored once a set exists).
///
/// Manifests and `Cargo.lock` always trigger: dependency changes never show
/// up in a source depinfo.
pub fn is_build_trigger(path: &Path, sources: &[PathBuf]) -> bool {
    if is_manifest(path) {
        return true;
    }
    if sources.is_empty() {
        return true;
    }
    sources.iter().any(|s| paths_match(path, s))
}

fn is_manifest(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some("Cargo.toml") | Some("Cargo.lock")
    )
}

fn canonicalize_best_effort(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
