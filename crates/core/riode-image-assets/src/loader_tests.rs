// Responsibility: Protects baked image loading and invalid-artifact fallback behavior.

use super::load_baked_asset;
use maio_compiler::{AlphaKind, ArtifactHeader, ArtifactKind};
use maio_core::AssetId;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// An identity from its canonical hex — the only public way to name one
/// (`roadmap/audit.md` H9: bytes are crate-private, the journal owns the hash).
fn asset_id(fill: u8) -> AssetId {
    let hex = format!("{fill:02x}").repeat(16);
    hex.parse().expect("a canonical id")
}

fn asset_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "riode-image-artifact-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

struct ArtifactFixture<'a> {
    kind: ArtifactKind,
    alpha: AlphaKind,
    dimensions: (u32, u32),
    pixels: &'a [u8],
}

fn write_artifact(directory: &Path, id: AssetId, fixture: ArtifactFixture<'_>) {
    let ArtifactFixture {
        kind,
        alpha,
        dimensions: (width, height),
        pixels,
    } = fixture;
    let header = ArtifactHeader {
        kind,
        alpha,
        width,
        height,
        source_hash: [1; 16],
        engine_hash: [2; 16],
    };
    let mut bytes = header.encode(pixels.len() as u64).to_vec();
    bytes.extend_from_slice(pixels);
    std::fs::write(directory.join(format!("{}.bin", id.as_hex())), bytes).unwrap();
}

#[test]
fn baked_premultiplied_pixels_load_unchanged() {
    let directory = asset_dir();
    let id = asset_id(3);
    let pixels = [100, 25, 0, 128];
    write_artifact(&directory, id, ArtifactFixture {
        kind: ArtifactKind::Image,
        alpha: AlphaKind::Premultiplied,
        dimensions: (1, 1),
        pixels: &pixels,
    });

    let loaded = load_baked_asset(id, 4, 5, &directory);

    assert_eq!((loaded.width, loaded.height), (1, 1));
    assert_eq!(loaded.data.as_slice(), &pixels);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn straight_alpha_is_converted_to_the_scene_pixel_convention() {
    let directory = asset_dir();
    let id = asset_id(4);
    write_artifact(&directory, id, ArtifactFixture {
        kind: ArtifactKind::Image,
        alpha: AlphaKind::Straight,
        dimensions: (1, 1),
        pixels: &[200, 80, 40, 128],
    });

    let loaded = load_baked_asset(id, 4, 5, &directory);

    assert_eq!(loaded.data.as_slice(), &[100, 40, 20, 128]);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn wrong_kind_or_malformed_pixels_keep_the_declared_placeholder_size() {
    let directory = asset_dir();
    let wrong_kind = asset_id(5);
    write_artifact(&directory, wrong_kind, ArtifactFixture {
        kind: ArtifactKind::Shader,
        alpha: AlphaKind::Premultiplied,
        dimensions: (1, 1),
        pixels: &[0; 4],
    });
    let malformed = asset_id(6);
    write_artifact(&directory, malformed, ArtifactFixture {
        kind: ArtifactKind::Image,
        alpha: AlphaKind::Premultiplied,
        dimensions: (1, 1),
        pixels: &[0; 3],
    });

    for id in [wrong_kind, malformed] {
        let loaded = load_baked_asset(id, 4, 5, &directory);
        assert_eq!((loaded.width, loaded.height), (4, 5));
        assert!(loaded.data.iter().all(|pixel| *pixel == 0));
    }

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_claim_is_released_by_dropping_it() {
    let id = AssetId::hash(b"claim", b"", "test");
    let first = crate::loader::InFlight::claim(id).expect("the first claim wins");
    assert!(
        crate::loader::InFlight::claim(id).is_none(),
        "a second bake of the same asset must be refused"
    );
    drop(first);
    assert!(
        crate::loader::InFlight::claim(id).is_some(),
        "a released claim must be retryable: that is the whole point of the marker"
    );
}
