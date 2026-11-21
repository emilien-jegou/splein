// Responsibility: Stacking layer depth specification and order resolution.

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ZIndex(pub i32);

impl ZIndex {
    pub const AUTO: Self = Self(0);
    pub const OVERLAY: Self = Self(10_000);

    #[inline(always)]
    pub const fn new(level: i32) -> Self {
        Self(level)
    }

    #[inline(always)]
    pub fn is_auto(&self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub fn level(&self) -> i32 {
        self.0
    }
}

impl From<i32> for ZIndex {
    #[inline(always)]
    fn from(v: i32) -> Self {
        Self(v)
    }
}
