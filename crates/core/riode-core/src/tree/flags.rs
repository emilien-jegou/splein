// Single responsibility: Dirty state bitflags for orthogonal invalidation tracking.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// Bitflags representing invalidation categories across the frame pipeline.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct DirtyFlags(pub u8);

impl DirtyFlags {
    pub const NONE: Self = Self(0);
    pub const MEASURE: Self = Self(1 << 0);
    pub const LAYOUT: Self = Self(1 << 1);
    pub const PAINT: Self = Self(1 << 2);
    pub const INTERACTION: Self = Self(1 << 3);
    /// Scroll-offset shift: paint-class like PAINT (never triggers layout), but
    /// tracked separately so damage/compile can apply the scroll rule
    /// (clip-threaded old+new / strip+blit) instead of the repaint rule.
    pub const SCROLL: Self = Self(1 << 5);
    /// Indicates that at least one descendant within this subtree has dirty flags.
    pub const SUBTREE_DIRTY: Self = Self(1 << 4);
    /// The stream of the chunk that carries this node's own commands no longer describes it.
    ///
    /// The second question a mark has to answer, and not the one above it. `SUBTREE_DIRTY` says
    /// "something in this subtree changed", which is what damage walks on; a chunk only re-bakes
    /// when the change is *in the part it emits itself*, because a change inside a child chunk
    /// cannot move a single command of the parent's stream. Set on the changed node and lifted to
    /// the one chunk root whose stream carries it (`tree/invalidation.rs`), never past it.
    pub const CONTENT_DIRTY: Self = Self(1 << 6);

    #[inline(always)]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Whether ANY of the masked bits is set [S2-2].
    ///
    /// Note the trap this exists to close: `contains(A | B)` is true only
    /// when BOTH are set. A cleanliness check written as
    /// `!dirty.contains(MEASURE | LAYOUT | PAINT)` treats a PAINT-only node
    /// as clean (it lacks MEASURE/LAYOUT) and skips work it needed. Any
    /// "does this node have any of these flags" test must use this.
    #[inline(always)]
    pub fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline(always)]
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    #[inline(always)]
    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }
}

impl Default for DirtyFlags {
    #[inline(always)]
    fn default() -> Self {
        Self::NONE
    }
}

impl BitOr for DirtyFlags {
    type Output = Self;
    #[inline(always)]
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for DirtyFlags {
    #[inline(always)]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for DirtyFlags {
    type Output = Self;
    #[inline(always)]
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for DirtyFlags {
    #[inline(always)]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl Not for DirtyFlags {
    type Output = Self;
    #[inline(always)]
    fn not(self) -> Self::Output {
        Self(!self.0)
    }
}
