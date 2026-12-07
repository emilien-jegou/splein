// Responsibility: Appending a probed source and its typed parameters to the workspace journal.

use std::path::{Path, PathBuf};

use maio::Maiodb;
use maio_core::{AssetSource, AssetTask, AssetId, TaskSpec};
use proc_macro2::Span;
use thiserror::Error;

use crate::source::ReadAsset;

#[derive(Debug, Error)]
pub enum RegisterError {
    #[error(transparent)]
    Journal(#[from] maio::MaioError),
    #[error(transparent)]
    Task(#[from] maio_core::TaskError),
}

/// Outcome of a registration: the identity the macro embeds, and the journal
/// file the caller should declare as a build dependency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub id: AssetId,
    pub manifest: PathBuf,
}

/// Register `spec` against the probed source and return its identity.
///
/// Registration is idempotent: re-expanding the same macro against unchanged
/// bytes appends nothing, so the journal stays proportional to the number of
/// call sites rather than to the number of builds.
pub fn register_task<T: TaskSpec>(
    asset: &ReadAsset,
    spec: &T,
    span: Span,
) -> Result<Registration, RegisterError> {
    let source = AssetSource::Path {
        path: asset.path().rel().to_path_buf(),
        content_hash: asset.content_hash(),
    };
    let task = AssetTask::new(source, spec, callsite(span, asset.path().rel()))?;

    let db = Maiodb::open_workspace(asset.root())?;
    let id = db.register(&task)?.id();
    Ok(Registration {
        id,
        manifest: db.manifest_path().to_path_buf(),
    })
}

/// `file:line:column` when the span carries a real location, otherwise the
/// asset's own path — a journal entry naming neither is useless for debugging.
fn callsite(span: Span, rel: &Path) -> Option<String> {
    let file = span.file();
    if !file.is_empty() {
        let start = span.start();
        return Some(format!("{file}:{}:{}", start.line, start.column));
    }
    Some(rel.to_string_lossy().into_owned())
}
