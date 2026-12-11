// Responsibility: Dynamic ortho and composite source-origin uniform rings.

use super::*;

/// Bytes one geo slot occupies in the ring: the crate's slot size, not a number of its own, because
/// the shader's `GeoSlot` is padded out to it.
fn geo_slot_bytes() -> u64 {
    riode_render_contract::GEO_SLOT_BYTES as u64
}

use std::cell::Cell;

/// A live dynamic-uniform slot: the 256-byte-aligned offset a bind must pass.
///
/// Not a bare `u32`. `unwrap_or(0)` used to stand in for a slot the ring could not hand out, and
/// offset 0 is the *surface's* ortho — so a target that ran out of ring was silently drawn in window
/// coordinates instead of not drawn at all, which reads as a geometry bug three modules away. Only
/// the allocators below mint one of these, so a caller cannot manufacture an offset.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct UniformSlot(u32);

impl UniformSlot {
    /// The byte offset a dynamic bind passes.
    pub(crate) fn offset(self) -> u32 {
        self.0
    }

    /// Slot 0: the surface's own matrix, rewritten once per frame by `reset_material_cursors`
    /// with the window's size.
    ///
    /// The one slot that is never allocated, because it is not per-draw — it is the matrix of a draw
    /// whose target *is* the window. Naming it here is what keeps a bare `0` from being the thing a
    /// caller writes when an allocation fails.
    pub(crate) fn surface() -> Self {
        UniformSlot(0)
    }
}

/// The ring could not hand out a slot for this frame's draw count.
///
/// A returned error rather than a fallback: the caller's only correct move is to skip the draw, and
/// the alternative — binding slot 0 — draws the target through the window's matrix.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct RingFull {
    /// Which ring ran out, for the one log line the caller writes.
    pub(crate) ring: &'static str,
}

impl StagingBuffers {
    /// Slot 0 of the ring is written per frame by [`Self::reset_material_cursors`], which
    /// is where the window size belongs — so this takes no dimensions at all instead of
    /// accepting two it would silently ignore.
    pub(super) fn create_ortho(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("riode-wgpu-ortho-ring"),
            size: 256 * 1024,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-wgpu-ortho-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(256),
                }),
            }],
        });
        (buf, bg)
    }

    /// Resets dynamic uniform ring offsets at the start of each frame.
    pub(crate) fn reset_material_cursors(&self, width: u32, height: u32) {
        self.material_geo_cursor.set(0);
        self.material_uniform_cursor.set(0);
        self.src_origin_cursor.set(0);
        // Slot 0 is the surface ortho. Cached material/effect bind groups read
        // a fixed slice at offset 0, and the main scene pass uses offset 0.
        let data = [width as f32, height as f32, 0.0, 0.0];
        let mut shadow = self.ortho_shadow.borrow_mut();
        shadow[..16].copy_from_slice(bytemuck::cast_slice(&data));
        self.ortho_cursor.set(256);
    }

    /// Allocates an offset into the dynamic Geo uniform buffer (aligned to 256 bytes).
    ///
    /// `None` when the frame's draw count exceeds the ring. Callers must skip
    /// the draw: advancing past capacity previously wrote beyond the buffer,
    /// which is a wgpu validation error and drops the whole frame.
    pub(crate) fn alloc_geo_offset(&self) -> Option<u32> {
        self.alloc_geo_slots(1)
    }

    /// Allocates `slots` consecutive geo slots and returns the first one's byte offset.
    ///
    /// One reservation, not `slots` of them, because an instanced draw reads its geometry as an
    /// array of slots (`riode_render_contract::Lane::Instances`): the elements have to be the ones
    /// that follow each other, and the slot size is the crate's, not a number of its own.
    pub(crate) fn alloc_geo_slots(&self, slots: u32) -> Option<u32> {
        self.reserve(
            &self.material_geo_cursor,
            self.material_geo_cap,
            "geo",
            geo_slot_bytes().checked_mul(u64::from(slots))?,
        )
    }

    /// Allocates an offset into the dynamic Chain uniform buffer (aligned to 256 bytes).
    pub(crate) fn alloc_uniform_offset(&self, size: usize) -> Option<u32> {
        self.alloc_uniform_slots(size, 1)
    }

    /// Allocates `slots` consecutive payload slots for a block of `size` bytes each.
    ///
    /// The slot's size is [`riode_render_contract::param_slot_bytes`]'s, which is the padding the
    /// shader declares: the array's elements and the ring's slots are one number.
    pub(crate) fn alloc_uniform_slots(&self, size: usize, slots: u32) -> Option<u32> {
        let slot = riode_render_contract::param_slot_bytes(size) as u64;
        self.reserve(
            &self.material_uniform_cursor,
            self.material_uniform_cap,
            "uniform",
            slot.checked_mul(u64::from(slots))?,
        )
    }

    /// Moves a ring's cursor past `bytes`, or reports that the ring has no room for them.
    fn reserve(
        &self,
        cursor: &Cell<u32>,
        cap: u64,
        ring: &'static str,
        bytes: u64,
    ) -> Option<u32> {
        let offset = cursor.get();
        let next = u64::from(offset).checked_add(bytes)?;
        if next > cap {
            warn_ring_overflow(ring, cap);
            return None;
        }
        let next = u32::try_from(next).ok()?;
        cursor.set(next);
        Some(offset)
    }

    /// Allocates a 256-byte ortho slot for a target covering `width x height` **device px**, whose
    /// device-space origin is `origin`.
    ///
    /// Device px, not texels: the composed vertex stage divides a device position by this extent
    /// to reach clip space, so a target materialised at fewer texels than it covers normalises
    /// exactly like a 1:1 one (II.7.4).
    pub(crate) fn alloc_ortho(
        &self,
        width: f32,
        height: f32,
        origin: Point,
    ) -> Result<UniformSlot, RingFull> {
        let offset = self.ortho_cursor.get();
        let next = offset.checked_add(256).ok_or(RingFull { ring: "ortho" })?;
        if next as usize > self.ortho_shadow.borrow().len() {
            warn_ring_overflow("ortho", self.ortho_shadow.borrow().len() as u64);
            return Err(RingFull { ring: "ortho" });
        }
        let data = [width, height, origin.x, origin.y];
        let mut shadow = self.ortho_shadow.borrow_mut();
        shadow[offset as usize..offset as usize + 16].copy_from_slice(bytemuck::cast_slice(&data));
        self.ortho_cursor.set(next);
        Ok(UniformSlot(offset))
    }

    /// Allocates a 256-byte source-rect slot: the source's device-space origin, and the device
    /// extent it covers.
    ///
    /// A zero extent means the source holds one texel per device pixel and the composite reads it
    /// texel-exact. A non-zero one means the source was materialised at a node's declared
    /// resolution (II.7.4) and the composite has to reconstruct it over that extent.
    pub(crate) fn alloc_src_rect(
        &self,
        origin: Point,
        extent: (f32, f32),
    ) -> Result<UniformSlot, RingFull> {
        let offset = self.src_origin_cursor.get();
        let next = offset.checked_add(256).ok_or(RingFull { ring: "src-rect" })?;
        if next as usize > self.src_origin_shadow.borrow().len() {
            warn_ring_overflow("src-rect", self.src_origin_shadow.borrow().len() as u64);
            return Err(RingFull { ring: "src-rect" });
        }
        let data = [origin.x, origin.y, extent.0, extent.1];
        let mut shadow = self.src_origin_shadow.borrow_mut();
        shadow[offset as usize..offset as usize + 16].copy_from_slice(bytemuck::cast_slice(&data));
        self.src_origin_cursor.set(next);
        Ok(UniformSlot(offset))
    }

    /// Uploads the used ortho/source-origin slots, skipping the bytes each buffer already holds.
    pub(crate) fn flush_layer_uniforms(&self, queue: &wgpu::Queue) -> u64 {
        let ortho_used = self.ortho_cursor.get() as usize;
        let src_used = self.src_origin_cursor.get() as usize;
        let mut written = 0;
        if ortho_used > 0 {
            let shadow = self.ortho_shadow.borrow();
            written += write_prefix(
                queue,
                &self.ortho_buf,
                &mut self.ortho_uploaded.borrow_mut(),
                &shadow[..ortho_used],
            );
        }
        if src_used > 0 {
            let shadow = self.src_origin_shadow.borrow();
            written += write_prefix(
                queue,
                &self.src_origin_buf,
                &mut self.src_origin_uploaded.borrow_mut(),
                &shadow[..src_used],
            );
        }
        written as u64
    }
}
