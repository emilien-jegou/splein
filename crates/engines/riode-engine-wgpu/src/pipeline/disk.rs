// Responsibility: The on-disk pipeline cache — where it lives, what seeded it, when it is written.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How long a write-back waits after the previous one.
///
/// Compilation is bursty — a new paint shape compiles several variants of the same module in one
/// frame — and the cache is only worth serialising once the burst is over. This is also the
/// interval `get_data` itself is gated on, because serialising the whole cache every frame would
/// cost more than the thing it records.
const WRITE_BACK_INTERVAL: Duration = Duration::from_secs(2);

/// `u64::MAX` as "never written", so the first burst is not held back by the interval.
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
    written: AtomicU64,
    last_write: AtomicU64,
    started: Instant,
}

impl PipelineCacheFile {
    /// Opens the cache for this device, seeding it from the file this adapter wrote last time.
    ///
    /// Absent `Features::PIPELINE_CACHE` the result is disabled rather than empty: a missing
    /// measurement and a zero must not look alike, and it is the same rule the GPU-time work
    /// follows.
    pub(crate) fn open(device: &wgpu::Device, info: &wgpu::AdapterInfo) -> Self {
        let started = Instant::now();
        let disabled = Self {
            cache: None,
            path: None,
            seeded: 0,
            written: AtomicU64::new(NEVER),
            last_write: AtomicU64::new(NEVER),
            started,
        };
        if !device.features().contains(wgpu::Features::PIPELINE_CACHE) || cache_disabled() {
            return disabled;
        }
        let path = cache_path(info);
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
            written: AtomicU64::new(NEVER),
            last_write: AtomicU64::new(NEVER),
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

    /// Writes the cache back when it grew, at most once per [`WRITE_BACK_INTERVAL`].
    ///
    /// Called once per frame. The cheap gate — the interval — is checked before `get_data`,
    /// because that call serialises the whole cache and a frame that composed nothing must not
    /// pay for it.
    pub(crate) fn flush(&self) {
        let Some(cache) = self.cache.as_ref() else {
            return;
        };
        let Some(path) = self.path.as_ref() else {
            return;
        };
        let now = self.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        let last = self.last_write.load(Ordering::Relaxed);
        if last != NEVER && now.saturating_sub(last) < WRITE_BACK_INTERVAL.as_millis() as u64 {
            return;
        }
        let Some(data) = cache.get_data() else {
            return;
        };
        self.last_write.store(now, Ordering::Relaxed);
        if data.len() as u64 == self.written.load(Ordering::Relaxed) {
            return;
        }
        if write_atomically(path, &data).is_ok() {
            self.written.store(data.len() as u64, Ordering::Relaxed);
        }
    }
}

/// `RIODE_PIPELINE_CACHE=off` turns the disk half off, leaving compilation per-process.
fn cache_disabled() -> bool {
    matches!(
        std::env::var("RIODE_PIPELINE_CACHE").as_deref(),
        Ok("off") | Ok("0") | Ok("false")
    )
}

/// `$XDG_CACHE_HOME/riode/pipeline-cache/<adapter>-<driver>-<wgpu major>.bin`.
///
/// `RIODE_PIPELINE_CACHE_DIR` overrides the directory: a probe that asserts the write-back has to
/// own the file it inspects, and a test that wrote into the developer's real cache would be
/// testing the wrong file half the time.
fn cache_path(info: &wgpu::AdapterInfo) -> Option<PathBuf> {
    let dir = match std::env::var_os("RIODE_PIPELINE_CACHE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => cache_dir()?.join("riode").join("pipeline-cache"),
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
