// Responsibility: The on-disk pipeline cache — where it lives, what seeded it, when it is written.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::imports::counts;

/// How long a write-back waits after a compile *landed*, and the whole reason it is not "every
/// frame".
///
/// Compilation is bursty — a new paint shape compiles six variants of itself in one click — and
/// serialising the whole cache after each one would cost more than the thing it records. Keyed on
/// the last compile rather than on the last write, because a burst that starts just before the
/// window closes used to have its debounce outlive the process: a page whose only new pipelines
/// arrived on a click never persisted them, and the next run recompiled all six from scratch.
///
/// A quarter of a second is longer than any burst this engine produces (the widest measured is
/// 150 ms) and shorter than a page stays alive after one.
const WRITE_BACK_DEBOUNCE: Duration = Duration::from_millis(250);

/// `u64::MAX` as "never": no compile waiting to be written, or no write yet.
const NEVER: u64 = u64::MAX;

/// One process's pipeline cache: the wgpu handle, the file behind it, and how far behind it is.
///
/// `wgpu::PipelineCache` is seeded at device creation and handed to every pipeline the engine
/// builds. wgpu already discards data written by another wgpu version or an incompatible driver,
/// and the file name carries the adapter and driver so those mismatches are rare rather than
/// routine.
pub(crate) struct PipelineCacheFile {
    cache: Option<wgpu::PipelineCache>,
    path: Option<PathBuf>,
    /// Bytes the file held when the cache was opened. Available even when the backend then
    /// refuses them, which is why it is read here rather than asked back from wgpu.
    seeded: u64,
    /// The moment this cache is worth writing, `NEVER` while there is nothing to write.
    ///
    /// A *when*, not a *whether*: the caller that knows the burst has finished (a frame that
    /// compiled the pipeline itself) sets it to now, and the one that cannot know (a compile
    /// landing from the thread, while its peers are still running) sets it a debounce into the
    /// future. Both then share one gate and one question — `now >= ready_at`.
    ready_at: AtomicU64,
    written: AtomicU64,
    started: Instant,
}

impl PipelineCacheFile {
    /// Opens the cache for this device, seeding it from the file this adapter wrote last time.
    ///
    /// Absent `Features::PIPELINE_CACHE` the result is disabled rather than empty: a missing
    /// measurement and a zero must not look alike, and it is the same rule the GPU-time work
    /// follows.
    pub(crate) fn open(
        device: &wgpu::Device,
        info: &wgpu::AdapterInfo,
        cache: &crate::options::PipelineCache,
    ) -> Self {
        let started = Instant::now();
        let disabled = Self {
            cache: None,
            path: None,
            seeded: 0,
            ready_at: AtomicU64::new(NEVER),
            written: AtomicU64::new(NEVER),
            started,
        };
        if !device.features().contains(wgpu::Features::PIPELINE_CACHE)
            || matches!(cache, crate::options::PipelineCache::Off)
        {
            return disabled;
        }
        let path = cache_path(info, cache);
        let data = path.as_deref().and_then(|path| std::fs::read(path).ok());
        let seeded = data.as_ref().map_or(0, |data| data.len() as u64);
        // SAFETY: the only writer of that file is `flush` below, so `data` is the output of a
        // previous `get_data` for this adapter — which is the contract `wgpu` states. `fallback`
        // then covers the case where it is not: a backend that cannot honour the seed degrades
        // to a no-op instead of failing the frame, because the file is a hint, never a
        // requirement.
        let cache = unsafe {
            device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                label: Some("riode-pipeline-cache"),
                data: data.as_deref(),
                fallback: true,
            })
        };
        Self {
            cache: Some(cache),
            path,
            seeded,
            ready_at: AtomicU64::new(NEVER),
            written: AtomicU64::new(NEVER),
            started,
        }
    }

    /// The handle to hand to `RenderPipelineDescriptor::cache`. `None` when unsupported.
    pub(crate) fn handle(&self) -> Option<&wgpu::PipelineCache> {
        self.cache.as_ref()
    }

    /// Bytes this process started with, from the file. `None` when the cache is disabled.
    pub(crate) fn seeded_bytes(&self) -> Option<u64> {
        self.cache.as_ref().map(|_| self.seeded)
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Notes a pipeline that landed **on the compile thread**, which is only half a burst.
    ///
    /// The frame that *draws* a new pipeline is not always the frame that can write: a deferred
    /// frame returns before the submit, an idle page never reaches it at all, and the write path sat
    /// behind both. A page whose only new pipelines arrived on a click could therefore run its whole
    /// life and never persist them, and the next process recompiled them from scratch — 25 ms a
    /// pipeline, in every run, forever. Hence a mark *and* a per-frame flush that is independent of
    /// which frame reaches a swapchain image.
    pub(crate) fn mark_compiled(&self) {
        let now = counts::nanos(self.started.elapsed().as_millis());
        self.ready_at
            .store(now + counts::nanos(WRITE_BACK_DEBOUNCE.as_millis()), Ordering::Relaxed);
    }

    /// Notes a pipeline **this frame compiled itself**: its burst is already over, so there is
    /// nothing to debounce. Not a micro-optimisation — an offscreen render has no present frame and
    /// therefore no other chance to write before its caller reads the file.
    pub(crate) fn mark_compiled_inline(&self) {
        self.ready_at
            .store(counts::nanos(self.started.elapsed().as_millis()), Ordering::Relaxed);
    }

    /// Writes the cache back once it is worth writing — see [`mark_compiled`](Self::mark_compiled).
    ///
    /// Called once per frame from both the render path and the present path. The gate is checked
    /// before `get_data`, because that call serialises the whole cache and a frame that compiled
    /// nothing must not pay for it.
    pub(crate) fn flush(&self) {
        self.write_back(false);
    }

    /// Writes whatever is left, however recently it landed.
    ///
    /// The last burst of a process has no settled state to be written from: an app that mounts
    /// something and then closes compiles six pipelines and exits a hundred milliseconds later,
    /// and those six are exactly the ones worth keeping. Called from the backend's `Drop`, where
    /// the device is still alive — which is the whole reason this is not a `Drop` on the cache.
    pub(crate) fn flush_on_exit(&self) {
        self.write_back(true);
    }

    /// Serialises the cache and replaces the file when what it holds is not what is there.
    ///
    /// `at_exit` skips the gate on purpose: a compile can land after the last frame that would
    /// collect it, so "nothing is ready to write" is then the wrong question — the file being
    /// shorter than the cache is the right one, which is the length check below.
    fn write_back(&self, at_exit: bool) {
        let Some(cache) = self.cache.as_ref() else {
            return;
        };
        let Some(path) = self.path.as_ref() else {
            return;
        };
        if !at_exit {
            let ready_at = self.ready_at.load(Ordering::Relaxed);
            let now = counts::nanos(self.started.elapsed().as_millis());
            if ready_at == NEVER || now < ready_at {
                return;
            }
        }
        let Some(data) = cache.get_data() else {
            // A backend reports the cache as *incomplete* by refusing to hand it over — a Vulkan
            // driver whose scratch buffer is full does exactly this, and everything compiled after
            // that point is then recompiled by the next process. Silent until now, which is why a
            // pipeline could cost 25 ms in every run of the same app and never get cheaper.
            riode_core::runtime::frame_trace::event("pipeline_cache.data", format_args!("none"));
            return;
        };
        riode_core::runtime::frame_trace::event(
            "pipeline_cache.data",
            format_args!("bytes={} seeded={}", data.len(), self.seeded),
        );
        if data.len() as u64 == self.written.load(Ordering::Relaxed) {
            return;
        }
        if write_atomically(path, &data).is_ok() {
            self.written.store(data.len() as u64, Ordering::Relaxed);
            // Cleared after the write, so a compile that lands while the file is being replaced
            // still leaves a reason to write again.
            self.ready_at.store(NEVER, Ordering::Relaxed);
        }
    }
}

/// `$XDG_CACHE_HOME/riode/pipeline-cache/<adapter>-<driver>-<wgpu major>.bin`.
///
/// [`PipelineCache::At`] overrides the directory: a probe that asserts the write-back has to own
/// the file it inspects, and a test that wrote into the developer's real cache would be testing
/// the wrong file half the time.
fn cache_path(info: &wgpu::AdapterInfo, cache: &crate::options::PipelineCache) -> Option<PathBuf> {
    let dir = match cache {
        crate::options::PipelineCache::At(dir) => dir.clone(),
        _ => cache_dir()?.join("riode").join("pipeline-cache"),
    };
    let adapter = sanitize(&info.name);
    let driver = sanitize(info.driver_info.split(['(', ' ']).next().unwrap_or("driver"));
    // The wgpu major is in the name because `get_data` is explicitly an implementation detail:
    // the next upgrade invalidates every file, and this keeps them from piling up.
    Some(dir.join(format!("{adapter}-{driver}-wgpu30.bin")))
}

/// `$XDG_CACHE_HOME`, else the platform's per-user cache directory.
///
/// Requiring `XDG_CACHE_HOME` silently disabled the cache on every session that
/// does not set it — most non-desktop logins, macOS and Windows — so each launch
/// recompiled every WGSL pipeline, the cost the cache exists to remove.
fn cache_dir() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("XDG_CACHE_HOME").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(explicit));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(local));
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".cache"))
}

/// The file name has to survive being a file name on every platform the engine builds for.
fn sanitize(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "unknown".to_string()
    } else {
        trimmed
    }
}

/// A half-written cache would be rejected by wgpu's own validation, but it would be rejected
/// every start from then on, so the file is replaced rather than truncated in place.
fn write_atomically(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, data)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_survives_the_adapter_string() {
        assert_eq!(
            sanitize("NVIDIA GeForce RTX 2070 with Max-Q Design"),
            "nvidia-geforce-rtx-2070-with-max-q-design"
        );
        assert_eq!(sanitize("Apple M1"), "apple-m1");
        assert_eq!(sanitize(""), "unknown");
        assert_eq!(sanitize("///"), "unknown");
    }
}
