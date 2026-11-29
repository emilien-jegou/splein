// Responsibility: Resolving a path written in a macro to its workspace-relative identity and absolute location.

//! Asset path resolution.
//!
//! The journal records a *workspace-relative* path, so a moved checkout or a
//! second machine still resolves; the macro gets the absolute path so it can
//! read the bytes now. Both come out of one resolution, which is why this type
//! carries the root it was resolved against.

use std::env;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use maio::Maiodb;

/// A resolved asset source: absolute for reading, relative for the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePath {
    abs: PathBuf,
    rel: PathBuf,
    root: PathBuf,
}

impl SourcePath {
    /// Absolute location of the source bytes.
    pub fn abs(&self) -> &Path {
        &self.abs
    }

    /// Workspace-relative identity recorded in `.maiodb`.
    pub fn rel(&self) -> &Path {
        &self.rel
    }

    /// Workspace root this path is relative to.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Every candidate a resolution tried, so the diagnostic can name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnresolvedAsset {
    pub intended: PathBuf,
    pub tried: Vec<PathBuf>,
}

impl fmt::Display for UnresolvedAsset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "asset `{}` not found", self.intended.display())?;
        let tried: Vec<String> = self.tried.iter().map(|p| p.display().to_string()).collect();
        write!(f, " (tried: {})", tried.join(", "))
    }
}

/// Resolve the string literal written in a macro.
///
/// The candidate order is fixed and documented rather than clever: crate
/// directory, crate `assets/`, parent `assets/`, parent directory. A miss
/// returns the primary candidate so the caller can still register a build
/// dependency on the path the author meant.
pub fn resolve_asset(written: &str) -> Result<SourcePath, UnresolvedAsset> {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let root = Maiodb::find_workspace_root(&manifest_dir).unwrap_or_else(|| manifest_dir.clone());
    let root = std::fs::canonicalize(&root).unwrap_or(root);

    let tried = candidates(&manifest_dir, written);
    for candidate in &tried {
        if let Ok(abs) = std::fs::canonicalize(candidate) {
            return Ok(SourcePath {
                rel: relativize(&root, &abs),
                abs,
                root,
            });
        }
    }

    Err(UnresolvedAsset {
        intended: tried[0].clone(),
        tried,
    })
}

fn candidates(manifest_dir: &Path, written: &str) -> Vec<PathBuf> {
    let parent = manifest_dir.parent();
    let mut tried = vec![manifest_dir.join(written), manifest_dir.join("assets").join(written)];
    if let Some(parent) = parent {
        tried.push(parent.join("assets").join(written));
        tried.push(parent.join(written));
    }
    tried
}

/// Strip `root` from `path`, keeping a lexical `..` chain when the asset lives
/// outside the workspace. Falls back to the absolute path when no prefix is
/// shared at all.
fn relativize(root: &Path, path: &Path) -> PathBuf {
    let root: Vec<Component<'_>> = root.components().collect();
    let full: Vec<Component<'_>> = path.components().collect();
    let common = root
        .iter()
        .zip(full.iter())
        .take_while(|(a, b)| a == b)
        .count();

    if common == 0 {
        return path.to_path_buf();
    }

    let mut rel = PathBuf::new();
    for _ in common..root.len() {
        rel.push("..");
    }
    for component in &full[common..] {
        rel.push(component.as_os_str());
    }
    rel
}
