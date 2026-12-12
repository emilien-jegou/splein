// Responsibility: A box's participation in its parent's free space — how it gives way, and its own bounds.

/// How one box gives way, and the bounds it never crosses.
///
/// One value rather than five loose style fields, because they answer one question — how much room
/// does this box take — and because every call site that needs one of them (the allocator, the
/// measure pass, the rect clamp) needs the answer together.
///
/// There is neither `grow` nor `shrink` here. The share of the free space a box *claims* is part of
/// its **size** (`Size::Fill { weight }`, written `w="fill(2)"`), and the room it refuses to *give*
/// is a floor (`min_width`/`min_height`, written `min_w`/`min_h`), because a floor is what a layout
/// can honour without losing content. A factor beside either was a second mechanism for one fact:
/// how much overflow a box takes is decided by how big it is (CSS's scaled shrink), and the one box
/// that must not give way states that with a minimum.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Flex {
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
}

impl Default for Flex {
    fn default() -> Self {
        Self {
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
        }
    }
}

impl Flex {
    pub const DEFAULT: Self = Self {
        min_width: None,
        max_width: None,
        min_height: None,
        max_height: None,
    };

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
