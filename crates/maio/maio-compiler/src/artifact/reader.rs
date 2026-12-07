// Responsibility: One single-pass fixed-width reader over an artifact's header bytes, and the
// byte-to-enum conversions that refuse an unknown discriminant.

//! The header is a fixed layout, so reading it is a walk in one direction: magic, version, kind,
//! alpha, six reserved bytes, width, height, two hashes, payload length. Before this, the decode
//! indexed fixed offsets with `try_into().unwrap()` and read the two enums with an inline `match`
//! whose arms disagreed — an unknown `kind` was an error, and an unknown `alpha` silently became
//! `Straight`. Both are `TryFrom<u8>` now, so every field is refused the same way, and the reader
//! cannot index past the slice it was handed.

use super::{AlphaKind, ArtifactError, ArtifactKind};
use crate::artifact::HEADER_SIZE;

/// What a field is called, so a truncated file says which field ran out.
pub(super) struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    /// A reader positioned at the first byte.
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// The next `width` bytes, or the field's name and how much was left.
    pub(super) fn take(&mut self, width: usize, field: &'static str) -> Result<&'a [u8], ArtifactError> {
        if self.rest.len() < width {
            return Err(ArtifactError::Corrupt(format!(
                "artifact truncated at `{field}`: wanted {width} bytes, {} left",
                self.rest.len()
            )));
        }
        let (head, tail) = self.rest.split_at(width);
        self.rest = tail;
        Ok(head)
    }

    /// One byte.
    pub(super) fn u8(&mut self, field: &'static str) -> Result<u8, ArtifactError> {
        let (first, rest) = self
            .rest
            .split_first()
            .ok_or_else(|| ArtifactError::Corrupt(format!("artifact truncated at `{field}`: no bytes left")))?;
        self.rest = rest;
        Ok(*first)
    }

    /// A little-endian `u32`.
    pub(super) fn u32(&mut self, field: &'static str) -> Result<u32, ArtifactError> {
        let bytes = self.take(4, field)?;
        Ok(u32::from_le_bytes(fixed(bytes, field)?))
    }

    /// A little-endian `u64`.
    pub(super) fn u64(&mut self, field: &'static str) -> Result<u64, ArtifactError> {
        let bytes = self.take(8, field)?;
        Ok(u64::from_le_bytes(fixed(bytes, field)?))
    }

    /// `N` bytes as an array — the two hashes and the magic.
    pub(super) fn array<const N: usize>(&mut self, field: &'static str) -> Result<[u8; N], ArtifactError> {
        let bytes = self.take(N, field)?;
        fixed(bytes, field)
    }
}

/// A slice the caller has already measured, as the fixed-width array its length promises.
///
/// The length is the argument's own (`take(N)` just returned it), so the failure is unreachable —
/// and it is an error rather than an `unwrap` because unreachable is a claim, not a proof.
fn fixed<const N: usize>(bytes: &[u8], field: &'static str) -> Result<[u8; N], ArtifactError> {
    <[u8; N]>::try_from(bytes)
        .map_err(|_| ArtifactError::Corrupt(format!("artifact `{field}` is {} bytes, wants {N}", bytes.len())))
}

impl TryFrom<u8> for ArtifactKind {
    type Error = ArtifactError;

    fn try_from(byte: u8) -> Result<Self, ArtifactError> {
        match byte {
            0 => Ok(Self::Image),
            1 => Ok(Self::Shader),
            2 => Ok(Self::Font),
            other => Err(ArtifactError::Corrupt(format!("Unknown artifact kind: {other}"))),
        }
    }
}

impl TryFrom<u8> for AlphaKind {
    type Error = ArtifactError;

    fn try_from(byte: u8) -> Result<Self, ArtifactError> {
        match byte {
            0 => Ok(Self::Premultiplied),
            1 => Ok(Self::Straight),
            // Refused rather than read as `Straight`: guessing here decodes an artifact nobody
            // wrote into plausible pixels with the wrong alpha convention.
            other => Err(ArtifactError::Corrupt(format!("Unknown alpha kind: {other}"))),
        }
    }
}

// The header reader is the only user of `HEADER_SIZE`; naming it here keeps the two in step.
const _: () = assert!(HEADER_SIZE == 4 + 4 + 1 + 1 + 6 + 4 + 4 + 16 + 16 + 8);
