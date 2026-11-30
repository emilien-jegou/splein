// Responsibility: A box's participation in its parent's free space — shrink, grow, and its own bounds.

/// How one box competes for its parent's main-axis space, and the bounds it never crosses.
///
/// One value rather than six loose style fields, because they answer one question — how much room
/// does this box take — and because every call site that needs one of them (the allocator, the
/// measure pass, the rect clamp) needs the answer together. `shrink: 1.0` is W3C Flexbox's default;
/// `grow: 0.0` means "take no free space", and `fill` is a grow of one.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Flex {
    /// How readily the box gives way when the line overflows. `0.0` holds its size absolutely.
    pub shrink: f32,
    /// Share of the main axis's free space. `fill` counts as `1.0`.
    pub grow: f32,
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
}

impl Default for Flex {
    fn default() -> Self {
        Self {
            shrink: 1.0,
            grow: 0.0,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
        }
    }
}

impl Flex {
    pub const DEFAULT: Self = Self {
        shrink: 1.0,
        grow: 0.0,
        min_width: None,
        max_width: None,
        min_height: None,
        max_height: None,
    };

    /// This box's weight in the main axis's free space.
    ///
    /// A `fill` is a grow of one, so `fill` + `grow=2` is 2 and `fill` alone is 1 — the number a
    /// reader predicts from either word, and the arithmetic every existing layout already had.
    pub fn weight(&self, is_fill: bool) -> f32 {
        if is_fill {
            self.grow.max(1.0)
        } else {
            self.grow.max(0.0)
        }
    }

    /// Whether this box takes any free space at all.
    pub fn takes_free_space(&self, is_fill: bool) -> bool {
        self.weight(is_fill) > 0.0
    }

    pub fn clamp_width(&self, value: f32) -> f32 {
        clamped(value, self.min_width, self.max_width)
    }

    pub fn clamp_height(&self, value: f32) -> f32 {
        clamped(value, self.min_height, self.max_height)
    }
}

/// Clamps one axis, with **`min` winning over `max`**: a box asked to be at least 600 and at most 400
/// is 600 whatever it asked for, because the floor is the one a layout can honour without losing
/// content. When the two agree, both apply.
fn clamped(value: f32, min: Option<f32>, max: Option<f32>) -> f32 {
    if let (Some(min), Some(max)) = (min, max) {
        if min > max {
            return min;
        }
    }
    let value = min.map_or(value, |min| value.max(min));
    max.map_or(value, |max| value.min(max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fill_is_a_grow_of_one() {
        let plain = Flex::DEFAULT;
        assert_eq!(plain.weight(true), 1.0);
        assert_eq!(plain.weight(false), 0.0);
        let doubled = Flex {
            grow: 2.0,
            ..Flex::DEFAULT
        };
        assert_eq!(doubled.weight(true), 2.0, "grow beats the fill's own 1");
        assert_eq!(doubled.weight(false), 2.0);
    }

    #[test]
    fn bounds_clamp_and_min_beats_max() {
        let bound = Flex {
            min_width: Some(280.0),
            max_width: Some(600.0),
            ..Flex::DEFAULT
        };
        assert_eq!(bound.clamp_width(100.0), 280.0);
        assert_eq!(bound.clamp_width(1200.0), 600.0);
        assert_eq!(bound.clamp_width(400.0), 400.0);
        let contradictory = Flex {
            min_width: Some(600.0),
            max_width: Some(400.0),
            ..Flex::DEFAULT
        };
        assert_eq!(contradictory.clamp_width(100.0), 600.0, "min wins");
        assert_eq!(contradictory.clamp_width(900.0), 600.0, "min wins");
    }

    #[test]
    fn no_bounds_change_nothing() {
        let free = Flex::DEFAULT;
        assert_eq!(free.clamp_width(0.0), 0.0);
        assert_eq!(free.clamp_height(1234.5), 1234.5);
    }
}
