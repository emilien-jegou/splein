// Single responsibility: The per-box layout offset — the displacement a moved box is rendered
// at while layout catches up, and the spring that decays it to exactly zero.

use super::imports::{layout_spring, DirtyFlags, Point, ScalarTrack, TreeArena};

/// One box's layout-driven displacement: where the box is *drawn* relative to
/// where layout just put it, on both axes.
///
/// This is the engine half of FLIP (`roadmap/animation-triggers.md`). The
/// layout pass already knows both ends of a move — it reads the box it is
/// about to overwrite — so the offset is seeded there, in the child's own
/// parent-space coordinates, and this struct only has to decay it home.
///
/// Three properties are deliberate, because a wrong one is invisible until the
/// motion shimmers:
///
/// - **The offset is integrated, never absolute.** Seeding adds the delta the
///   layout pass measured instead of storing a target position. At 4K a box at
///   x≈3800 has ~0.0005px of `f32` resolution, and the difference of two large
///   near-equal numbers loses exactly the subpixel this animation exists to
///   show.
/// - **The delta is taken before the device-pixel snap.** `resolved_rect` is
///   layout's answer, not the renderer's: the box's own subpixel settle
///   (`RectSettle`) runs later, in compile. Baking the snapped origin in would
///   fold the scale factor's rounding into the animation, and the last frame
///   would jump by a fraction.
/// - **Rest is exactly zero.** A spring settles within a tolerance, so a box
///   stops "animating" while still offset by a residue. [`Self::advance`]
///   snaps to exact zero below half a device pixel with the velocity spent,
///   which is what lets the box report an identity placement and the frame go
///   idle again.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LayoutOffset {
    /// Horizontal displacement in logical px; positive means "drawn right of
    /// its slot".
    pub(crate) x: ScalarTrack,
    /// Vertical displacement, same convention.
    pub(crate) y: ScalarTrack,
}

impl LayoutOffset {
    /// A fresh offset seeded `dx`/`dy` away from its slot, on its way home.
    pub(crate) fn new(dx: f32, dy: f32) -> Self {
        let spring = layout_spring();
        Self {
            x: ScalarTrack::new(spring, dx, 0.0),
            y: ScalarTrack::new(spring, dy, 0.0),
        }
    }

    /// Folds another move into the offset in flight.
    ///
    /// Position and velocity carry forward — a box that is already gliding and
    /// gets moved again continues from where it is, which is what makes a
    /// second reorder land on top of the first instead of teleporting home.
    /// Seeding from rest would throw away the undecayed remainder.
    pub(crate) fn seed(&mut self, dx: f32, dy: f32) {
        self.x.position += dx;
        self.y.position += dy;
    }

    /// Integrates `dt` seconds and reports whether the offset is now exactly
    /// zero (and so has no reason to exist).
    ///
    /// `rest_px` is the snap threshold in logical px — half a device pixel at
    /// the frame's scale factor. Below it, plus a spent velocity, the remaining
    /// displacement rounds to the same device pixel: continuing to spring is a
    /// box that never quite arrives and a frame that never goes idle.
    pub(crate) fn advance(&mut self, dt: f32, rest_px: f32) -> bool {
        self.x.advance(dt);
        self.y.advance(dt);
        let at_rest = self.x.position.abs() < rest_px
            && self.y.position.abs() < rest_px
            && self.x.velocity.abs() < REST_VELOCITY
            && self.y.velocity.abs() < REST_VELOCITY;
        if at_rest {
            self.x.position = 0.0;
            self.x.velocity = 0.0;
            self.y.position = 0.0;
            self.y.velocity = 0.0;
        }
        at_rest
    }

    /// Whether this offset displaces nothing at all.
    pub(crate) fn is_zero(&self) -> bool {
        self.x.position == 0.0 && self.y.position == 0.0
    }

    /// The displacement to draw the box at.
    pub(crate) fn offset(&self) -> Point {
        Point::new(self.x.position, self.y.position)
    }
}

/// Velocity below which the remaining motion is imperceptible, in logical px/s.
/// Paired with the half-device-pixel position threshold: a box under both is
/// finished, however soft its spring.
const REST_VELOCITY: f32 = 0.5;

/// Half a device pixel, in logical px: the widest displacement that still
/// rounds to a box's own device pixel.
pub(crate) fn rest_threshold(scale_factor: f32) -> f32 {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    0.5 / scale
}

/// The box `node` is drawn at: its layout rect, displaced by whatever offset is
/// still in flight.
///
/// The offset and the arithmetic that applies it live in one file, so "where is
/// this box drawn" has exactly one answer to read and one place to change. With
/// nothing in flight it returns the layout rect untouched — the addition is not
/// performed — which is what lets a still tree compile bit-identically to a
/// build without the builtin.
#[inline(always)]
pub(crate) fn painted_rect(node: &crate::tree::LayoutNode) -> crate::foundation::ResolvedRect {
    match node.layout_offset {
        Some(offset) if !offset.is_zero() => node.resolved_rect.shifted_by(offset.offset()),
        _ => node.resolved_rect,
    }
}

/// Advances every box whose layout moved it by `dt` seconds and retires the
/// ones that have arrived. Returns how many are still in flight.
///
/// Runs *before* layout: this frame's decay lands on the offset the last frame
/// left behind, and layout then seeds the inverse of the move it is about to
/// make — which is what draws a moved box where it *was* on the first frame,
/// FLIP's invert step. Running there also puts the dirty marks in before the
/// frame commit drains them, so a still-gliding box reaches this frame's damage
/// list; a mark written after the commit would only be seen next frame.
pub(crate) fn run_layout_motion(arena: &mut TreeArena, dt: f32, scale_factor: f32) -> usize {
    if arena.layout_movers.is_empty() {
        return 0;
    }
    // A viewport resize is not an arrangement change: it moves every box on
    // screen at once, and gliding through it would smear the whole layout
    // across the window. Drop what is in flight and land everything now.
    if arena.resize_window_active() {
        arena.clear_layout_offsets();
        return 0;
    }
    let rest_px = rest_threshold(scale_factor);
    let mut movers = std::mem::take(&mut arena.layout_movers);
    // A box that moved twice in one layout pass (a boundary re-layout) seeded
    // twice — the seeds telescope into one total displacement, but the entry
    // does not: advancing it twice in a frame would double its speed.
    movers.sort_unstable_by_key(|id| id.packed());
    movers.dedup();
    let mut in_flight = 0;
    for id in movers {
        if !arena.is_valid(id) {
            continue;
        }
        let Some(mut offset) = arena.get(id).layout_offset else {
            continue;
        };
        let settled = offset.advance(dt, rest_px);
        // Retired rather than kept at zero: a played-out spring carries the
        // parameters it started with, and the next move should use the current
        // default. Dropping it also restores the identity placement exactly.
        arena.get_mut(id).layout_offset = (!settled).then_some(offset);
        arena.mark_dirty(id, DirtyFlags::PAINT);
        if !settled {
            arena.layout_movers.push(id);
            in_flight += 1;
        }
    }
    in_flight
}
