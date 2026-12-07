// Responsibility: The .maiodb store: lock-guarded open, freshness-aware register, complete, and snapshot.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

#[allow(unused_imports)]
use fs4::FileExt;
use maio_core::{AssetId, AssetTask, MAIO_VERSION};

use crate::durability::{Acknowledged, Durability, Registered};
use crate::journal::{self, ArtifactMeta, Record};
use crate::{MaioError, Result};

pub const MANIFEST: &str = "manifest.maiodb";

#[derive(Debug, Default, Clone)]
pub struct Snapshot {
    pub tasks: BTreeMap<AssetId, AssetTask>,
    pub artifacts: BTreeMap<AssetId, ArtifactMeta>,
}

impl Snapshot {
    /// Tasks whose artifact is missing or was baked from different source bytes.
    ///
    /// Source content is not part of an asset id, so a stale artifact is the
    /// normal state after editing a file: the task keeps its identity and the
    /// recorded source hash is what decides whether a re-bake is owed.
    pub fn pending(&self) -> Vec<(AssetId, &AssetTask)> {
        self.tasks
            .iter()
            .filter(|(id, task)| match self.artifacts.get(id) {
                Some(meta) => task
                    .source_content_hash()
                    .is_some_and(|hash| hash != meta.source_hash),
                None => true,
            })
            .map(|(id, task)| (*id, task))
            .collect()
    }

    pub fn record_count(&self) -> usize {
        self.tasks.len() + self.artifacts.len()
    }
}

#[derive(Debug, Clone)]
pub struct Maiodb {
    path: PathBuf,
    root: Option<PathBuf>,
    durability: Durability,
}

impl Maiodb {
    pub fn open_workspace(start: &Path) -> Result<Self> {
        let ws_root = Self::find_workspace_root(start).unwrap_or_else(|| start.to_path_buf());
        let dir = ws_root.join("target").join(".maio");
        std::fs::create_dir_all(&dir).map_err(|e| MaioError::Io {
            context: "create target/.maio dir",
            source: e,
        })?;
        Ok(Self {
            path: dir.join(MANIFEST),
            root: Some(ws_root),
            durability: Durability::Buffered,
        })
    }

    pub fn at_manifest(path: PathBuf) -> Self {
        Self {
            path,
            root: None,
            durability: Durability::Buffered,
        }
    }

    /// Workspace root the journal was opened against, for resolving the
    /// workspace-relative source paths tasks are recorded with.
    pub fn workspace_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Choose what this store's acknowledgements will cover.
    ///
    /// The default is [`Durability::Buffered`] because the compiler registers
    /// once per call site per build, and a machine crash losing a *registration*
    /// is recoverable — the next build re-registers. A caller whose answer must
    /// survive power loss has to say so here rather than hope, and the answer it
    /// gets back says which mode it was.
    pub fn with_durability(mut self, durability: Durability) -> Self {
        self.durability = durability;
        self
    }

    pub fn manifest_path(&self) -> &Path {
        &self.path
    }

    /// Record a task and return its identity.
    ///
    /// A re-registration is appended only when the bake actually changed: same
    /// id but newer source bytes, different payload, or a new spec revision.
    /// Re-expanding an untouched macro therefore costs a replay and no write,
    /// which is what keeps the journal bounded by the number of call sites.
    pub fn register(&self, task: &AssetTask) -> Result<Registered> {
        let id = task.compute_id(MAIO_VERSION);

        let mut file = self.locked_exclusive()?;
        let replayed = journal::replay(&self.path)?;
        if replayed.torn.is_some() {
            journal::truncate(&self.path, replayed.len)?;
        }
        let known = snapshot_of(&replayed);
        let unchanged = known.tasks.get(&id).is_some_and(|prev| prev.matches_bake(task));
        if unchanged {
            return Ok(Registered::new(
                id,
                Acknowledged::new(self.durability, false),
            ));
        }
        journal::append(
            &mut file,
            &Record::Register {
                id,
                task: task.clone(),
            },
            self.syncs(),
        )?;
        Ok(Registered::new(
            id,
            Acknowledged::new(self.durability, true),
        ))
    }

    pub fn complete(&self, id: AssetId, meta: &ArtifactMeta) -> Result<Acknowledged> {
        let mut file = self.locked_exclusive()?;
        journal::append(
            &mut file,
            &Record::Complete {
                id,
                meta: meta.clone(),
            },
            self.syncs(),
        )?;
        Ok(Acknowledged::new(self.durability, true))
    }

    /// Whether an acknowledgement here implies a sync, read off the mode rather
    /// than from a second flag that could disagree with it.
    fn syncs(&self) -> bool {
        self.durability == Durability::Synced
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        if !self.path.exists() {
            return Err(MaioError::ManifestNotFound {
                path: self.path.clone(),
            });
        }
        let _guard = self.locked_shared()?;
        Ok(snapshot_of(&journal::replay(&self.path)?))
    }

    pub fn clear(&self) -> Result<()> {
        let file = self.locked_exclusive()?;
        file.set_len(0).map_err(|e| MaioError::Io {
            context: "journal clear",
            source: e,
        })
    }

    pub fn find_workspace_root(start: &Path) -> Option<PathBuf> {
        let mut current = Some(start.to_path_buf());
        while let Some(dir) = current {
            let cargo_toml = dir.join("Cargo.toml");
            if cargo_toml.is_file() {
                if let Ok(content) = std::fs::read_to_string(&cargo_toml) {
                    if content.contains("[workspace]") {
                        return Some(dir);
                    }
                }
            }
            current = dir.parent().map(Path::to_path_buf);
        }
        None
    }

    fn locked_exclusive(&self) -> Result<File> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(&self.path)
            .map_err(|e| MaioError::Io {
                context: "open manifest",
                source: e,
            })?;
        file.lock().map_err(|e| MaioError::Lock(e.to_string()))?;
        Ok(file)
    }

    fn locked_shared(&self) -> Result<File> {
        let file = File::open(&self.path).map_err(|e| MaioError::Io {
            context: "open manifest for read",
            source: e,
        })?;
        file.lock_shared()
            .map_err(|e| MaioError::Lock(e.to_string()))?;
        Ok(file)
    }
}

fn snapshot_of(replayed: &journal::Replayed) -> Snapshot {
    let mut state = Snapshot::default();
    for record in &replayed.records {
        match record {
            Record::Register { id, task } => {
                state.tasks.insert(*id, task.clone());
            }
            Record::Complete { id, meta } => {
                state.artifacts.insert(*id, meta.clone());
            }
        }
    }
    state
}
