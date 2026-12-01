// Responsibility: Engine-owned GPU allocation accounting (textures, buffers, pipelines).

use std::sync::atomic::{AtomicU64, Ordering};

use ::wgpu::TextureFormat;

/// Live GPU memory owned by this process's engine.
///
/// wgpu exposes object *counts* (`Instance::generate_report`) but no byte
/// totals, so bytes are summed by the engine from the resources it creates:
/// exact for riode's resources, missing only driver-side padding and
/// alignment. Counts come from wgpu itself, which makes them a leak detector:
/// a count growing across frames means a resource nobody released.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuMemoryReport {
    /// Bytes of engine-owned textures, buffers, and swapchain attachments.
    pub allocated_bytes: u64,
    /// Live wgpu texture objects.
    pub texture_objects: usize,
    /// Live wgpu buffer objects.
    pub buffer_objects: usize,
    /// Live render + compute pipelines.
    pub pipeline_objects: usize,
}

impl GpuMemoryReport {
    /// Adds another report's totals into this one.
    pub fn add(&mut self, other: Self) {
        self.allocated_bytes = self.allocated_bytes.saturating_add(other.allocated_bytes);
        self.texture_objects += other.texture_objects;
        self.buffer_objects += other.buffer_objects;
        self.pipeline_objects += other.pipeline_objects;
    }
}

/// Bytes of GPU memory created by this engine and still alive in the process.
///
/// Read after a phase to attribute what it left behind, or any time to sample
/// steady state. Reading never resets: the number always describes the whole
/// process, which is what an embedded or shared renderer is judged on.
#[must_use]
pub fn process_gpu_bytes() -> u64 {
    PROCESS_GPU_BYTES.load(Ordering::Relaxed)
}

/// GPU byte size of a texture with the given extent and format, one level.
#[must_use]
pub fn texture_bytes(width: u32, height: u32, format: TextureFormat) -> u64 {
    format.block_copy_size(None).map_or(0, |block| {
        u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(u64::from(block))
    })
}

/// GPU byte size of the first `levels` levels of a chain, level 0 upward, each halving with a
/// one-texel floor.
///
/// A chain does not cost its level-0 size. A capture allocated `mips + 1` levels carries nearly a
/// third more memory than the target it sits in, which is why the ledger books the chain.
#[must_use]
pub(crate) fn chain_levels_bytes(
    mut width: u32,
    mut height: u32,
    format: TextureFormat,
    levels: u32,
) -> u64 {
    let mut total = 0u64;
    for _ in 0..levels.max(1) {
        total = total.saturating_add(texture_bytes(width, height, format));
        width = (width / 2).max(1);
        height = (height / 2).max(1);
    }
    total
}

/// GPU byte size of a full mip chain, each level strictly smaller than the last
/// (`max(1)` per axis), which is the chain riode uploads for images.
#[must_use]
pub(crate) fn mip_chain_bytes(mut width: u32, mut height: u32, format: TextureFormat) -> u64 {
    let mut total = 0u64;
    loop {
        total = total.saturating_add(texture_bytes(width, height, format));
        if width == 1 && height == 1 {
            return total;
        }
        width = (width / 2).max(1);
        height = (height / 2).max(1);
    }
}

/// Process-wide bytes of GPU memory created by this engine and still alive.
static PROCESS_GPU_BYTES: AtomicU64 = AtomicU64::new(0);

/// Textures created by this engine that this process still owns.
static PROCESS_TEXTURES: AtomicU64 = AtomicU64::new(0);

/// Buffers created by this engine that this process still owns.
static PROCESS_BUFFERS: AtomicU64 = AtomicU64::new(0);

/// An allocation this engine made on the GPU.
///
/// A token, not a handle: it keeps the byte total accurate for the process
/// (what memory measurement needs) without tracking which driver object it
/// describes (which the driver and wgpu already do).
pub(crate) struct GpuAllocation {
    object: GpuObject,
    bytes: u64,
}

#[derive(Clone, Copy)]
enum GpuObject {
    Texture,
    Buffer,
}

impl GpuAllocation {
    /// Records a texture of `bytes` that now lives on the GPU.
    #[must_use]
    pub(crate) fn texture(bytes: u64) -> Self {
        PROCESS_GPU_BYTES.fetch_add(bytes, Ordering::Relaxed);
        PROCESS_TEXTURES.fetch_add(1, Ordering::Relaxed);
        Self {
            object: GpuObject::Texture,
            bytes,
        }
    }

    /// Records a buffer of `bytes` that now lives on the GPU.
    #[must_use]
    pub(crate) fn buffer(bytes: u64) -> Self {
        PROCESS_GPU_BYTES.fetch_add(bytes, Ordering::Relaxed);
        PROCESS_BUFFERS.fetch_add(1, Ordering::Relaxed);
        Self {
            object: GpuObject::Buffer,
            bytes,
        }
    }

    /// Byte size this allocation contributes.
    #[must_use]
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl Drop for GpuAllocation {
    fn drop(&mut self) {
        PROCESS_GPU_BYTES.fetch_sub(self.bytes, Ordering::Relaxed);
        let counter = match self.object {
            GpuObject::Texture => &PROCESS_TEXTURES,
            GpuObject::Buffer => &PROCESS_BUFFERS,
        };
        counter.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::wgpu::TextureFormat;

    /// Tests share the process and run concurrently; these two assert on the
    /// process-wide total, so they take turns.
    static PROCESS_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn single_level_is_width_times_height_times_block() {
        assert_eq!(texture_bytes(16, 8, TextureFormat::Rgba8Unorm), 16 * 8 * 4);
        assert_eq!(texture_bytes(2048, 2048, TextureFormat::R8Unorm), 4 << 20);
    }

    #[test]
    fn mip_chain_adds_every_level_down_to_one_by_one() {
        // 4x4, 2x2, 1x1 RGBA8: 64 + 16 + 4 = 84 bytes.
        assert_eq!(mip_chain_bytes(4, 4, TextureFormat::Rgba8Unorm), 84);
        // Odd sizes round down with a floor of one: 5x3 -> 2x1 -> 1x1 = 72.
        assert_eq!(mip_chain_bytes(5, 3, TextureFormat::Rgba8Unorm), 72);
        assert_eq!(mip_chain_bytes(1, 1, TextureFormat::Rgba8Unorm), 4);
    }

    #[test]
    fn adding_reports_sums_bytes_and_counts() {
        let a = GpuMemoryReport {
            allocated_bytes: 10,
            texture_objects: 1,
            ..GpuMemoryReport::default()
        };
        let b = GpuMemoryReport {
            allocated_bytes: 5,
            buffer_objects: 2,
            pipeline_objects: 3,
            ..GpuMemoryReport::default()
        };
        let mut total = a;
        total.add(b);
        assert_eq!(total.allocated_bytes, 15);
        assert_eq!(total.texture_objects, 1);
        assert_eq!(total.buffer_objects, 2);
        assert_eq!(total.pipeline_objects, 3);
    }

    #[test]
    fn allocations_account_and_release_bytes() {
        let _guard = PROCESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let before = PROCESS_GPU_BYTES.load(Ordering::Relaxed);
        {
            let texture = GpuAllocation::texture(4096);
            assert_eq!(texture.bytes(), 4096);
            assert_eq!(
                PROCESS_GPU_BYTES.load(Ordering::Relaxed),
                before + 4096,
                "texture bytes are counted while alive"
            );
            let buffer = GpuAllocation::buffer(256);
            drop(buffer);
            assert_eq!(
                PROCESS_GPU_BYTES.load(Ordering::Relaxed),
                before + 4096,
                "dropping a buffer releases its bytes"
            );
        }
        assert_eq!(
            PROCESS_GPU_BYTES.load(Ordering::Relaxed),
            before,
            "dropping the last allocation restores the total"
        );
    }

    #[test]
    fn sampling_reads_the_total_without_resetting_it() {
        let _guard = PROCESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let _allocation = GpuAllocation::texture(2048);
        let first = process_gpu_bytes();
        assert_eq!(
            process_gpu_bytes(),
            first,
            "sampling reads the whole process, it does not reset it"
        );
        assert!(first >= 2048);
    }
}
