// Responsibility: Reading an asset's bytes once and hashing them for journal freshness.

use std::io;
use std::path::Path;

use crate::workspace::SourcePath;

/// Source bytes a task was registered against, with the hash the artifact
/// header is later compared to.
#[derive(Clone, Debug)]
pub struct ReadAsset {
    path: SourcePath,
    bytes: Vec<u8>,
    content_hash: [u8; 16],
}

impl ReadAsset {
    pub fn path(&self) -> &SourcePath {
        &self.path
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn abs(&self) -> &Path {
        self.path.abs()
    }

    pub fn root(&self) -> &Path {
        self.path.root()
    }

    /// BLAKE3-16 of the bytes, recorded on the task so the baker can tell a
    /// stale artifact from a fresh one without re-hashing the file itself.
    pub fn content_hash(&self) -> [u8; 16] {
        self.content_hash
    }
}

/// Read and hash the source. The read is unavoidable — the macro needs the
/// bytes to probe dimensions — so the hash comes free from the same buffer.
pub fn read_asset(path: SourcePath) -> io::Result<ReadAsset> {
    let bytes = std::fs::read(path.abs())?;
    let mut content_hash = [0u8; 16];
    content_hash.copy_from_slice(&blake3::hash(&bytes).as_bytes()[..16]);
    Ok(ReadAsset {
        path,
        bytes,
        content_hash,
    })
}
