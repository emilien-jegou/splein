// Responsibility: The logical resources a frame's plan reads and writes: identity, versions, shape.

/// Logical identity of one resource, stable across the versions a frame produces of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// Widescreen frames hold far fewer resources than this; the width is what keeps the id from
/// being a silent cap on layer count.
pub(crate) struct ResourceId(pub(crate) u16);

/// One version of a [`ResourceId`]. A write produces the next version; a read names the version
/// it consumes, so no node can read a texture it did not ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Version(pub(crate) u16);

/// The pixel shape a resource is allocated with. Deliberately the plan's own enum rather than
/// `wgpu::TextureFormat`: the plan is what a backend would have to satisfy, not the reverse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Rgba16Float,
}

impl Format {
    /// Bytes one texel of this format occupies.
    pub(crate) const fn bytes_per_texel(self) -> u64 {
        match self {
            Self::Rgba16Float => 8,
        }
    }
}

/// Why the frame needs a resource. This is the class the allocation is judged in: a transient of
/// one role may reuse another's memory when their lifetimes do not overlap, and the ledger
/// reports per role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// The frame's own target chain (the surface, or a layer's content).
    Target,
    /// A ping-pong half of a split chain.
    Scratch,
    /// A layer's backdrop snapshot and the Gaussian levels built over it.
    Capture,
}

/// Everything a resource must be allocated as, for the whole frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ResourceSpec {
    pub(crate) role: Role,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: Format,
    /// Levels *below* level 0; `0` is a single-level texture.
    pub(crate) mips: u32,
}

impl ResourceSpec {
    /// Bytes the whole allocation occupies, mip chain included.
    ///
    /// Mirrors `report::mip_chain_bytes`: each level halves, floored at one texel, because that is
    /// what the driver allocates for a chain that keeps halving.
    pub(crate) fn bytes(&self) -> u64 {
        let texel = self.format.bytes_per_texel();
        let mut total = 0u64;
        let (mut width, mut height) = (self.width.max(1) as u64, self.height.max(1) as u64);
        for _ in 0..=self.mips {
            total += width * height * texel;
            width = (width / 2).max(1);
            height = (height / 2).max(1);
        }
        total
    }
}
