// Responsibility: Task identity by source name, recorded source freshness, and typed payload contracts.

//! Task representations, source identity, and serialization contracts.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::{AssetId, MAIO_VERSION};

/// Bumped whenever the composition in [`AssetTask::compute_id`] changes.
///
/// Every id ever journaled is invalidated by a bump, which is the point: an
/// artifact whose identity was derived by different rules must never be served.
pub const IDENTITY_SCHEME: u32 = 2;

#[derive(Debug, Error)]
pub enum TaskError {
    #[error("failed to encode task payload: {0}")]
    Encode(#[from] postcard::Error),
    #[error("failed to decode task payload: {0}")]
    Decode(postcard::Error),
}

/// Where the raw bytes of an asset originate.
///
/// [`AssetSource::Path`] carries a *workspace-relative* path: the journal must
/// survive a checkout moving on disk, and a second machine must be able to read
/// it. The content hash beside it is freshness metadata, never identity.
///
/// # What a path's *name* means for identity
///
/// The identity of a file source is the path **as the task was registered**,
/// byte for byte, and not a canonical form of it. Two consequences, both
/// deliberate:
///
/// - `img/a.png` and `./img/a.png` are two identities for one file. The store
///   keys on the name the code wrote, so it never has to ask the filesystem
///   what a name means: no `stat`, no symlink resolution, no query at all —
///   which is what keeps registration a compile-time-only step.
/// - A relocation of the checkout does not move the identity, as long as the
///   workspace-relative spelling is unchanged, because nothing absolute is
///   hashed.
///
/// The cost is a duplicate bake for a differently spelled path, which is a cache
/// entry and not a correctness question. Canonicalizing instead would make an
/// identity depend on where the tree sits and which symlinks exist, so the same
/// registration could name two different artifacts on two machines.
///
/// Neither form is portable across platforms (the path bytes are the platform's
/// encoding), and that is fine: the journal and the artifact store are
/// per-checkout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetSource {
    Path {
        path: PathBuf,
        content_hash: [u8; 16],
    },
    Inline(Vec<u8>),
}

impl AssetSource {
    pub fn as_path(&self) -> Option<&Path> {
        match self {
            Self::Path { path, .. } => Some(path),
            Self::Inline(_) => None,
        }
    }

    pub fn content_hash(&self) -> Option<&[u8; 16]> {
        match self {
            Self::Path { content_hash, .. } => Some(content_hash),
            Self::Inline(_) => None,
        }
    }

    /// Absolute location of the source bytes, rooted at the workspace for
    /// relative paths. `None` for inline sources, which have no file.
    pub fn resolved(&self, root: &Path) -> Option<PathBuf> {
        match self {
            Self::Path { path, .. } if path.is_absolute() => Some(path.clone()),
            Self::Path { path, .. } => Some(root.join(path)),
            Self::Inline(_) => None,
        }
    }

    /// Feed the source's *name* into an identity hash.
    ///
    /// A file source contributes its path, not its bytes: editing an asset
    /// refreshes one task instead of registering a second one and orphaning the
    /// first. Inline sources have no name, so their bytes are the identity.
    fn update_identity(&self, hasher: &mut blake3::Hasher) {
        match self {
            Self::Path { path, .. } => {
                hasher.update(b"path:");
                hasher.update(path.as_os_str().as_encoded_bytes());
            }
            Self::Inline(bytes) => {
                hasher.update(b"inline:");
                hasher.update(bytes);
            }
        }
    }
}

/// Trait implemented by domain-specific task parameters (e.g. ImageTask).
pub trait TaskSpec: Serialize + DeserializeOwned + Send + Sync + 'static {
    const KIND: &'static str;

    /// Bumped whenever the payload shape or this task's bake semantics change.
    ///
    /// Unlike [`IDENTITY_SCHEME`], this is per task kind: a font pipeline can
    /// evolve without invalidating every rasterized image.
    const VERSION: u32 = 1;
}

/// Generic, domain-agnostic task recorded in .maiodb.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetTask {
    pub kind: String,
    /// [`TaskSpec::VERSION`] of the spec this payload was encoded from.
    pub spec_version: u32,
    pub source: AssetSource,
    pub payload: Vec<u8>,
    pub callsite: Option<String>,
}

impl AssetTask {
    /// Construct a task with an explicit source, typed parameters, and callsite metadata.
    pub fn new<T: TaskSpec>(
        source: AssetSource,
        spec: &T,
        callsite: Option<String>,
    ) -> Result<Self, TaskError> {
        let payload = postcard::to_stdvec(spec)?;
        Ok(Self {
            kind: T::KIND.to_string(),
            spec_version: T::VERSION,
            source,
            payload,
            callsite,
        })
    }

    pub fn to_spec<T: TaskSpec>(&self) -> Result<T, TaskError> {
        postcard::from_bytes(&self.payload).map_err(TaskError::Decode)
    }

    /// Content-addressed AssetId over the task's *identity*.
    ///
    /// Identity is (scheme, kind, spec version, source name, payload,
    /// engine version). Source *content* is deliberately absent: freshness is
    /// carried by the artifact header's recorded source hash, so an edited file
    /// maps onto the same id and the cached artifact is re-baked in place.
    ///
    /// "Source name" is the registered spelling, not a canonical path — see
    /// [`AssetSource::Path`] for what that deliberately does and does not
    /// promise; `tests/identity.rs` pins each arm.
    pub fn compute_id(&self, engine_version: &str) -> AssetId {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&IDENTITY_SCHEME.to_le_bytes());
        hasher.update(&[0x00]);
        hasher.update(self.kind.as_bytes());
        hasher.update(&[0x01]);
        hasher.update(&self.spec_version.to_le_bytes());
        hasher.update(&[0x02]);
        self.source.update_identity(&mut hasher);
        hasher.update(&[0x03]);
        hasher.update(&self.payload);
        hasher.update(&[0x04]);
        hasher.update(engine_version.as_bytes());
        AssetId::seal(&hasher)
    }

    pub fn id(&self) -> AssetId {
        self.compute_id(MAIO_VERSION)
    }

    /// Hash of the source bytes this task was registered against, when the
    /// source is a file. `None` for inline sources, whose content is identity.
    pub fn source_content_hash(&self) -> Option<[u8; 16]> {
        self.source.content_hash().copied()
    }

    pub fn source_path(&self) -> Option<&Path> {
        self.source.as_path()
    }

    /// Absolute source path, with a relative workspace path joined onto `root`.
    pub fn source_abs(&self, root: &Path) -> Option<PathBuf> {
        self.source.resolved(root)
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// True when `other` describes the same bake: same spec revision, same
    /// payload, already registered against the current source bytes.
    pub fn matches_bake(&self, other: &Self) -> bool {
        self.spec_version == other.spec_version
            && self.payload == other.payload
            && self.source_content_hash() == other.source_content_hash()
    }
}
