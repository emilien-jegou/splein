// Responsibility: On-demand resolution, dev fast-path loading, and background JIT asset compilation.

use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::raster::ImageProcessor;
use super::pixels::premultiply_rgba8;
use maio_core::AssetId;
use maio_compiler::{AlphaKind, ArtifactKind};
use riode_core::scene::image::ImageSource;
use riode_elements_tasks::IMAGE_KIND;

static IN_FLIGHT: Mutex<Option<HashSet<AssetId>>> = Mutex::new(None);

/// One asset's claim on a background bake: dropping it clears the marker.
///
/// The marker used to be a bare insert before a `std::thread::spawn`, and
/// `spawn` panics when the OS refuses a thread. One refused thread therefore
/// left the id claimed for the life of the process, and the claim is the retry
/// gate — the asset never baked again. A value that owns its own removal closes
/// every road out of the set except a drop, including a failed spawn, which now
/// drops the closure it never ran.
struct InFlight(AssetId);

impl InFlight {
    /// Claim `asset_id`, or `None` when a bake already holds it.
    fn claim(asset_id: AssetId) -> Option<Self> {
        let mut guard = IN_FLIGHT.lock();
        let set = guard.get_or_insert_with(HashSet::new);
        if !set.insert(asset_id) {
            return None;
        }
        Some(Self(asset_id))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        if let Some(set) = IN_FLIGHT.lock().as_mut() {
            set.remove(&self.0);
        }
    }
}

#[cfg(test)]
#[path = "loader_tests.rs"]
mod tests;

/// Resolves a compiled image artifact, with the development source/JIT fallback.
///
/// The identity arrives as the canonical hex a build printed, not as sixteen loose bytes: an
/// `AssetId` is the blake3 identity of `(input, transform, engine_version)` (`roadmap/audit.md` H9),
/// and the only public ways to obtain one are computing it or parsing that hex. A string the macro
/// emitted and this function would not parse is a broken build, and it says so with a placeholder
/// rather than a panic on the paint path.
pub fn load_asset(id: &str, width: u32, height: u32, rel_asset_dir: &Path) -> ImageSource {
    let base_dir = resolve_workspace_dir();
    let asset_dir = base_dir.join(rel_asset_dir);
    let Ok(asset_id) = id.parse::<AssetId>() else {
        tracing::error!(%id, "image asset id is not a canonical AssetId; painting a placeholder");
        return ImageSource::empty_placeholder(width, height);
    };
    let path = asset_dir.join(format!("{}.bin", asset_id.as_hex()));

    // 1. If artifact is already baked, read directly
    if path.exists() {
        return load_baked_asset(asset_id, width, height, &asset_dir);
    }

    // 2. Dev mode: spawn background bake and return fast-path source on frame 1
    #[cfg(debug_assertions)]
    {
        spawn_jit_bake(asset_id, asset_dir, base_dir.clone());
        if let Some(src) = dev_load_source(&base_dir, asset_id) {
            return src;
        }
    }

    ImageSource::empty_placeholder(width, height)
}

fn load_baked_asset(
    asset_id: AssetId,
    fallback_width: u32,
    fallback_height: u32,
    asset_dir: &Path,
) -> ImageSource {
    let placeholder = || ImageSource::empty_placeholder(fallback_width, fallback_height);
    let Ok(mut artifact) = maio_compiler::load(asset_dir, &asset_id) else {
        tracing::warn!(id = %asset_id.short_hex(), "could not decode baked image artifact");
        return placeholder();
    };
    if artifact.header.kind != ArtifactKind::Image {
        tracing::warn!(id = %asset_id.short_hex(), "asset artifact is not an image");
        return placeholder();
    }
    if artifact.header.alpha == AlphaKind::Straight {
        premultiply_rgba8(&mut artifact.pixels);
    }
    ImageSource::try_from_rgba8(
        artifact.header.width,
        artifact.header.height,
        artifact.pixels,
    )
    .unwrap_or_else(|| {
        tracing::warn!(id = %asset_id.short_hex(), "image artifact dimensions do not match its pixels");
        placeholder()
    })
}

#[cfg(debug_assertions)]
fn dev_load_source(base_dir: &Path, asset_id: AssetId) -> Option<ImageSource> {
    let db = maio::Maiodb::open_workspace(base_dir).ok()?;
    let snap = db.snapshot().ok()?;
    let task = snap.tasks.get(&asset_id)?;
    // Tasks record workspace-relative sources, so the read is rooted at the
    // workspace, not at whichever crate happened to call in.
    let root = db.workspace_root().unwrap_or(base_dir);
    let source_path = task.source_abs(root)?;

    let img = image::open(&source_path).ok()?;
    let mut rgba = img.into_rgba8();
    premultiply_rgba8(rgba.as_mut());
    tracing::info!(id = %asset_id.short_hex(), "dev fast-path loaded source directly");
    Some(ImageSource::from_rgba8(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

#[cfg(debug_assertions)]
fn spawn_jit_bake(asset_id: AssetId, asset_dir: PathBuf, base_dir: PathBuf) {
    let Some(claim) = InFlight::claim(asset_id) else {
        return;
    };

    // `Builder::spawn` answers a `Result` where `spawn` panics: a refused thread
    // is a logged failure and a released claim, not a permanent suppression.
    let spawned = std::thread::Builder::new()
        .name(format!("maio-bake-{}", asset_id.short_hex()))
        .spawn(move || {
            // The claim lives exactly as long as this bake, and its drop is the
            // only thing that clears the marker — including on a panic that
            // escapes the `catch_unwind` below.
            let _claim = claim;
            let res = std::panic::catch_unwind(|| {
            let db = match maio::Maiodb::open_workspace(&base_dir) {
                Ok(db) => db,
                Err(e) => {
                    tracing::error!(?e, "JIT bake: failed to open workspace maiodb");
                    return;
                }
            };
            let snap = match db.snapshot() {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(?e, "JIT bake: failed to snapshot maiodb");
                    return;
                }
            };
            let task = match snap.tasks.get(&asset_id) {
                Some(t) => t,
                None => {
                    tracing::error!(id = %asset_id.short_hex(), "JIT bake: task not in manifest");
                    return;
                }
            };

            tracing::info!(id = %asset_id.short_hex(), "background JIT compiling image...");
            let mut registry = maio_compiler::ProcessorRegistry::new();
            registry.register(IMAGE_KIND, ImageProcessor);
            let root = db.workspace_root().unwrap_or(&base_dir).to_path_buf();
            let compiler = maio_compiler::Compiler::new(root, asset_dir, registry);
            match maio_compiler::compile_and_commit(&db, &compiler, &[(asset_id, task.clone())]) {
                Ok(rep) => {
                    for f in &rep.failed {
                        tracing::error!(id = %f.id.short_hex(), err = %f.error, "JIT bake processor failed");
                    }
                    if rep.is_ok() {
                        tracing::info!(id = %asset_id.short_hex(), "JIT bake completed & committed to maiodb!");
                    }
                }
                Err(e) => tracing::error!(?e, "JIT compile_and_commit error"),
            }
        });

        if let Err(panic) = res {
            tracing::error!(?panic, "JIT bake thread panicked");
        }
        });

    if let Err(error) = spawned {
        tracing::error!(
            id = %asset_id.short_hex(),
            %error,
            "JIT bake: no thread; the asset will be retried on the next frame"
        );
    }
}

fn resolve_workspace_dir() -> PathBuf {
    if let Ok(cargo_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(cargo_dir);
        if path.ends_with("examples/images-demo") {
            if let Some(root) = path.parent().and_then(Path::parent) {
                return root.to_path_buf();
            }
        }
        return path;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
