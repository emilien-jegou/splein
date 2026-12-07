// Single responsibility: Binary format layout, serialization, and disk I/O for baked asset artifacts.

mod reader;

use maio_core::{AssetId, MAIO_VERSION};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

pub const FORMAT_VERSION: u32 = 1;
pub const MAX_TEXTURE_EDGE: u32 = 2048;
pub const HEADER_SIZE: usize = 64;
const MAGIC: &[u8; 4] = b"MAIO";
static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

/// What an artifact holds. The byte values are part of the on-disk format.
///
/// `Image` is the only variant the compiler can write: a processor returns an
/// [`ImageArtifact`](crate::ImageArtifact), and the header is built from it. The
/// other two are ids, reserved so a shader or font artifact does not have to
/// renumber the format later — no code path produces them, and `load` refuses
/// what it cannot interpret rather than pretending otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ArtifactKind {
    Image = 0,
    Shader = 1,
    Font = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AlphaKind {
    Premultiplied = 0,
    Straight = 1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactHeader {
    pub kind: ArtifactKind,
    pub alpha: AlphaKind,
    pub width: u32,
    pub height: u32,
    pub source_hash: [u8; 16],
    pub engine_hash: [u8; 16],
}

impl ArtifactHeader {
    /// The header for a baked image: the one artifact shape a processor returns.
    ///
    /// A constructor rather than a struct literal at the call site, so the
    /// kind/alpha/geometry triple is decided in one place — and so a new
    /// artifact shape has exactly one place to be added.
    pub fn for_image(
        image: &crate::ImageArtifact,
        source_hash: [u8; 16],
        engine_hash: [u8; 16],
    ) -> Self {
        Self {
            kind: ArtifactKind::Image,
            alpha: AlphaKind::Premultiplied,
            width: image.width,
            height: image.height,
            source_hash,
            engine_hash,
        }
    }

    pub fn size_on_disk(&self) -> u64 {
        HEADER_SIZE as u64 + (self.width as u64 * self.height as u64 * 4)
    }

    pub fn encode(&self, payload_len: u64) -> [u8; HEADER_SIZE] {
        let mut out = [0u8; HEADER_SIZE];
        out[0..4].copy_from_slice(MAGIC);
        out[4..8].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        out[8] = self.kind as u8;
        out[9] = self.alpha as u8;
        // bytes 10..16 reserved
        out[16..20].copy_from_slice(&self.width.to_le_bytes());
        out[20..24].copy_from_slice(&self.height.to_le_bytes());
        out[24..40].copy_from_slice(&self.source_hash);
        out[40..56].copy_from_slice(&self.engine_hash);
        out[56..64].copy_from_slice(&payload_len.to_le_bytes());
        out
    }

    /// Reads a header, refusing an unknown discriminant in every field.
    ///
    /// One pass over the bytes, in layout order, so a truncated file names the field it ran out
    /// at — there is no length check up front for the same reason: "Header too short" cannot say
    /// *which* field was short, and the reader always can.
    pub fn decode(bytes: &[u8]) -> Result<(Self, u64), ArtifactError> {
        let mut cursor = reader::Cursor::new(bytes);
        if &cursor.array::<4>("magic")? != MAGIC {
            return Err(ArtifactError::Corrupt("Invalid magic bytes".into()));
        }
        let version = cursor.u32("format version")?;
        if version != FORMAT_VERSION {
            return Err(ArtifactError::VersionMismatch {
                expected: FORMAT_VERSION,
                got: version,
            });
        }
        let kind = ArtifactKind::try_from(cursor.u8("artifact kind")?)?;
        let alpha = AlphaKind::try_from(cursor.u8("alpha kind")?)?;
        // bytes 10..16 are reserved, and the slot is spent rather than skipped by offset.
        cursor.take(6, "reserved header bytes")?;
        let width = cursor.u32("width")?;
        let height = cursor.u32("height")?;
        let source_hash = cursor.array("source hash")?;
        let engine_hash = cursor.array("engine hash")?;
        let payload_len = cursor.u64("payload length")?;

        Ok((
            Self {
                kind,
                alpha,
                width,
                height,
                source_hash,
                engine_hash,
            },
            payload_len,
        ))
    }
}

pub struct Artifact {
    pub header: ArtifactHeader,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Error)]
pub enum ArtifactError {
    #[error("artifact format corruption: {0}")]
    Corrupt(String),
    #[error("format version mismatch: expected {expected}, got {got}")]
    VersionMismatch { expected: u32, got: u32 },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn engine_hash() -> &'static [u8; 16] {
    static HASH: std::sync::OnceLock<[u8; 16]> = std::sync::OnceLock::new();
    HASH.get_or_init(|| {
        let mut h = [0u8; 16];
        h.copy_from_slice(&blake3::hash(MAIO_VERSION.as_bytes()).as_bytes()[..16]);
        h
    })
}

pub fn path_for(out_dir: &Path, id: &AssetId) -> PathBuf {
    out_dir.join(format!("{}.bin", id.as_hex()))
}

pub fn write(out_dir: &Path, id: &AssetId, artifact: &Artifact) -> Result<u64, ArtifactError> {
    std::fs::create_dir_all(out_dir)?;
    let path = path_for(out_dir, id);
    let header_bytes = artifact.header.encode(artifact.pixels.len() as u64);

    let mut buf = Vec::with_capacity(HEADER_SIZE + artifact.pixels.len());
    buf.extend_from_slice(&header_bytes);
    buf.extend_from_slice(&artifact.pixels);

    write_atomically(&path, &buf)?;
    Ok((HEADER_SIZE + artifact.pixels.len()) as u64)
}

fn write_atomically(path: &Path, contents: &[u8]) -> Result<(), std::io::Error> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    loop {
        let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(
            ".{name}.{}.{}.tmp",
            std::process::id(),
            sequence
        ));
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let result = file.write_all(contents).and_then(|()| {
            file.sync_all()?;
            std::fs::rename(&temporary, path)
        });
        if result.is_err() {
            drop(std::fs::remove_file(&temporary));
        }
        return result;
    }
}

/// Loads and validates a compiled artifact by its content-addressed asset ID.
pub fn load(out_dir: &Path, id: &AssetId) -> Result<Artifact, ArtifactError> {
    let path = path_for(out_dir, id);
    let bytes = std::fs::read(path)?;
    let (header, payload_len) = ArtifactHeader::decode(&bytes)?;
    let payload = decode_payload(&bytes, payload_len)?;
    let pixels = payload.to_vec();
    Ok(Artifact { header, pixels })
}

/// The payload slice an artifact's header describes, or why it cannot be read.
///
/// Both directions are checked. Undersized input is a truncated artifact, which
/// was always refused; *oversized* input was not, so a file carrying anything
/// after the declared payload — a concatenation, a stale append, a tampered
/// header that understates its data — loaded as if it were the artifact the
/// header describes. An artifact is exactly a header plus its payload, so the
/// second half of the rule is that there is nothing left over.
fn decode_payload(bytes: &[u8], payload_len: u64) -> Result<&[u8], ArtifactError> {
    let payload_len = usize::try_from(payload_len)
        .map_err(|_| ArtifactError::Corrupt("Payload length does not fit memory".into()))?;
    let end = HEADER_SIZE
        .checked_add(payload_len)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| ArtifactError::Corrupt("Payload extends past end of artifact".into()))?;
    if bytes.len() != end {
        return Err(ArtifactError::Corrupt(format!(
            "{} bytes past the declared payload: the artifact is not the size its header states",
            bytes.len() - end
        )));
    }
    Ok(&bytes[HEADER_SIZE..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_decoder_rejects_truncated_and_unrepresentable_lengths() {
        let bytes = [0; HEADER_SIZE + 4];
        assert!(matches!(
            decode_payload(&bytes, u64::MAX),
            Err(ArtifactError::Corrupt(_))
        ));
        assert!(matches!(
            decode_payload(&bytes, 5),
            Err(ArtifactError::Corrupt(_))
        ));
        assert_eq!(decode_payload(&bytes, 4).expect("payload").len(), 4);
    }

    /// The other half of the rule: an artifact ends where its header says it
    /// does. A file with bytes left over is refused instead of read as if the
    /// extra data were not there.
    #[test]
    fn payload_decoder_rejects_bytes_past_the_declared_end() {
        let mut bytes = vec![0u8; HEADER_SIZE + 4];
        assert!(decode_payload(&bytes, 4).is_ok());

        bytes.push(0);
        match decode_payload(&bytes, 4) {
            Err(ArtifactError::Corrupt(reason)) => {
                assert!(reason.contains("past the declared payload"), "{reason}");
            }
            other => panic!("a trailing byte must be refused, got {other:?}"),
        }
    }

    fn header_bytes(kind: u8, alpha: u8) -> [u8; HEADER_SIZE] {
        let mut bytes = [0u8; HEADER_SIZE];
        bytes[0..4].copy_from_slice(MAGIC);
        bytes[4..8].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes[8] = kind;
        bytes[9] = alpha;
        bytes[16..20].copy_from_slice(&40u32.to_le_bytes());
        bytes[20..24].copy_from_slice(&24u32.to_le_bytes());
        bytes[56..64].copy_from_slice(&(40u64 * 24 * 4).to_le_bytes());
        bytes
    }

    /// The gate for D7: a flag byte nobody wrote is corruption, in *both* fields. `alpha` used to
    /// read as `Straight`, so an artifact from a future writer decoded into plausible pixels with
    /// the wrong alpha convention.
    #[test]
    fn an_unknown_discriminant_is_corrupt_in_every_field() {
        let unknown_alpha = header_bytes(ArtifactKind::Image as u8, 2);
        assert!(matches!(
            ArtifactHeader::decode(&unknown_alpha),
            Err(ArtifactError::Corrupt(_))
        ));
        let unknown_kind = header_bytes(3, AlphaKind::Straight as u8);
        assert!(matches!(
            ArtifactHeader::decode(&unknown_kind),
            Err(ArtifactError::Corrupt(_))
        ));
        let both = header_bytes(ArtifactKind::Font as u8, AlphaKind::Premultiplied as u8);
        let (header, payload_len) = ArtifactHeader::decode(&both).expect("a well-formed header");
        assert_eq!(header.alpha, AlphaKind::Premultiplied);
        assert_eq!((header.width, header.height), (40, 24));
        assert_eq!(payload_len, 40 * 24 * 4);
    }

    /// A short file names the field it ran out at, rather than a bare "corrupt".
    #[test]
    fn a_truncation_names_the_field() {
        let header = header_bytes(ArtifactKind::Image as u8, AlphaKind::Straight as u8);
        match ArtifactHeader::decode(&header[..HEADER_SIZE - 3]) {
            Err(ArtifactError::Corrupt(message)) => {
                assert!(message.contains("payload length"), "named: {message}");
            }
            other => panic!("expected a corrupt header, got {other:?}"),
        }
    }

    #[test]
    fn artifact_replacement_is_atomic_and_leaves_no_temporary_file() {
        let directory = std::env::temp_dir().join(format!(
            "maio-artifact-test-{}-{}",
            std::process::id(),
            NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("asset.bin");
        std::fs::write(&path, b"old").unwrap();

        write_atomically(&path, b"new artifact").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"new artifact");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
