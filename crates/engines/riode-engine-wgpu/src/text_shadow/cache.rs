// Responsibility: The blurred-silhouette texture cache — keying, retention,
// and the invalidation window.

use std::sync::Arc;

use rustc_hash::FxHashMap;

use super::super::image::ImageGpu;

/// GPU key tag for adopted blur textures: a bit the image cache's
/// allocation-pointer keys never set, so the two key spaces cannot collide.
const SHADOW_KEY_TAG: usize = 1 << (usize::BITS - 1);

/// One cached blur: the composited texture plus the frame it was last used.
struct CachedBlur {
    gpu: Arc<ImageGpu>,
    frame: u64,
}

/// The blur stage's per-renderer state: the texture cache and the lazily
/// built pipelines.
///
/// Cache rule: a hit reuses the blurred texture; a miss re-renders. A moving
/// run changes its pen origin, so its identity — and with it the key —
/// changes every frame: moving text pays for its blur each frame. A
/// stationary run keeps one key, so it pays once. The shadow colour, the
/// layer's parameters and the device scale are part of the key, so any of
/// them invalidates too. Entries unused for `RETAIN_FRAMES` are pruned; a
/// cached chunk still replaying holds the texture's `Arc`, so pruning never
/// dangles a replay — the next re-emission just re-renders.
pub(crate) struct TextShadowStage {
    /// The ledger the adopted blur textures book into. Private until the renderer installs its
    /// own (`Self::set_meter`), so a batch built on its own in a test books into itself.
    meter: Arc<crate::report::GpuMeter>,
    cache: FxHashMap<u64, CachedBlur>,
    pub(crate) pipes: Option<crate::text_shadow::gpu::ShadowPipelines>,
    next_key: usize,
}

/// Frames an entry may sit untouched before pruning.
const RETAIN_FRAMES: u64 = 4;
/// Entry cap: the stalest entries evicted first when exceeded.
const MAX_ENTRIES: usize = 64;

impl TextShadowStage {
    pub(crate) fn new() -> Self {
        Self {
            meter: Arc::new(crate::report::GpuMeter::new()),
            cache: FxHashMap::default(),
            pipes: None,
            next_key: 0,
        }
    }

    /// Books future blur textures into `meter` — the renderer's ledger.
    pub(crate) fn set_meter(&mut self, meter: Arc<crate::report::GpuMeter>) {
        self.meter = meter;
    }

    /// The ledger this stage books into.
    pub(crate) fn meter(&self) -> &Arc<crate::report::GpuMeter> {
        &self.meter
    }

    /// Frame tick: prune entries not used within the retention window.
    pub(crate) fn begin_frame(&mut self, frame: u64) {
        self.cache
            .retain(|_, e| frame.saturating_sub(e.frame) <= RETAIN_FRAMES);
        while self.cache.len() > MAX_ENTRIES {
            let victim = self
                .cache
                .iter()
                .min_by_key(|(_, e)| e.frame)
                .map(|(k, _)| *k);
            match victim {
                Some(k) => {
                    self.cache.remove(&k);
                }
                None => break,
            }
        }
    }

    pub(crate) fn hit(&mut self, key: u64, frame: u64) -> Option<Arc<ImageGpu>> {
        let e = self.cache.get_mut(&key)?;
        e.frame = frame;
        Some(e.gpu.clone())
    }

    pub(crate) fn insert(&mut self, key: u64, gpu: Arc<ImageGpu>, frame: u64) {
        self.cache.insert(key, CachedBlur { gpu, frame });
    }

    pub(crate) fn alloc_key(&mut self) -> usize {
        self.next_key += 1;
        SHADOW_KEY_TAG | (self.next_key << 1)
    }
}
