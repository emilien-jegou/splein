// Responsibility: Remembers what the root capture already holds this frame, so a card whose
// backdrop is already in it neither copies nor chains it again.

use super::imports::*;

/// What a nesting depth's snapshot holds, and as of when.
#[derive(Clone, Copy)]
struct Captured {
    /// Union of the rects copied into the snapshot since it was last invalidated.
    rect: ResolvedRect,
    /// Levels built over that snapshot: a joiner may ask for no more than this.
    mips: u32,
    /// How many writes the frame had made when `rect` became true.
    at: usize,
}

/// The shared capture: one surface-sized snapshot per depth, and the writes that would spoil it.
///
/// Twenty glass buttons over one wallpaper copy out and chain the same backdrop twenty times.
/// The work is not per button — the snapshot is surface-sized and the level chain is built over
/// it — so the copies are the *same copy*, and only the fact that each `BeginLayer` redoes it
/// costs. Sharing is sound under one condition, and it is about pixels rather than about geometry:
/// the snapshot must still hold, inside the region the card will sample, the pixels the frame
/// target holds now. That is why the ledger tracks writes and not boxes — two cards may share a
/// capture when nothing has painted between them, whether or not their rects overlap.
///
/// Only the root depth is shared. A nested capture reads its parent's *content* target, whose
/// writes this ledger does not observe, so it cannot claim anything about them.
pub(crate) struct CaptureShare {
    writes: Vec<ResolvedRect>,
    /// Per depth, what the snapshot there holds. `None` until something captures at that depth.
    depths: Vec<Option<Captured>>,
}

impl CaptureShare {
    pub(crate) fn new() -> Self {
        Self {
            writes: Vec::new(),
            depths: Vec::new(),
        }
    }

    /// Records that the frame target now holds `rect` freshly painted.
    ///
    /// Called for the damage before the first op — every top-level draw this frame is inside it —
    /// and for each composite that lands on the surface, which is the write a card makes outside
    /// the damage.
    pub(crate) fn note_write(&mut self, rect: ResolvedRect) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        self.writes.push(rect);
    }

    /// Whether the snapshot at `depth` already holds what a layer would capture.
    pub(crate) fn holds(&self, depth: usize, rect: &ResolvedRect, mips: u32) -> bool {
        if depth != 0 || rect.width <= 0.0 || rect.height <= 0.0 {
            return false;
        }
        let Some(Some(captured)) = self.depths.first() else {
            return false;
        };
        captured.mips >= mips
            && captured.rect.contains_rect(rect)
            && !self.writes[captured.at.min(self.writes.len())..]
                .iter()
                .any(|write| write.intersects(rect))
    }

    /// Records that `rect` has just been copied into the snapshot at `depth` and `mips` levels
    /// built over it.
    pub(crate) fn captured(&mut self, depth: usize, rect: ResolvedRect, mips: u32) {
        if depth != 0 || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        if self.depths.is_empty() {
            self.depths.push(None);
        }
        let at = self.writes.len();
        let entry = match self.depths[0] {
            // The old area is still valid only if nothing painted inside it; otherwise this copy
            // is the snapshot's whole truth.
            Some(previous)
                if !self.writes[previous.at.min(self.writes.len())..]
                    .iter()
                    .any(|write| write.intersects(&previous.rect)) =>
            {
                Captured {
                    rect: union(&previous.rect, &rect),
                    mips: previous.mips.max(mips),
                    at,
                }
            }
            _ => Captured {
                rect,
                mips,
                at,
            },
        };
        self.depths[0] = Some(entry);
    }
}

/// The bounding box of two rects.
fn union(a: &ResolvedRect, b: &ResolvedRect) -> ResolvedRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    ResolvedRect::new(x, y, right - x, bottom - y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::new(x, y, w, h)
    }

    /// Two cards side by side: the second is served by the first's copy.
    #[test]
    fn a_second_card_joins_a_capture_nothing_has_painted_over() {
        let mut share = CaptureShare::new();
        share.note_write(rect(0.0, 0.0, 320.0, 200.0));
        let first = rect(20.0, 20.0, 60.0, 40.0);
        let second = rect(120.0, 20.0, 60.0, 40.0);

        assert!(!share.holds(0, &first, 2));
        share.captured(0, first, 2);
        assert!(share.holds(0, &first, 2));
        // `second` is not inside the captured rect yet, even though nothing painted it.
        assert!(!share.holds(0, &second, 2));
        // Its own copy widens what the snapshot holds, because nothing wrote since.
        share.captured(0, second, 2);
        assert!(share.holds(0, &first, 2));
        assert!(share.holds(0, &second, 2));
    }

    /// A card that composites between two others spoils the region only where it lands.
    #[test]
    fn a_write_inside_the_rect_spoils_the_capture_and_only_there() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        let far = rect(200.0, 150.0, 40.0, 30.0);
        share.captured(0, card, 2);
        share.captured(0, far, 2);
        // A composite over the first card's box.
        share.note_write(card);
        assert!(
            !share.holds(0, &card, 2),
            "a capture survived a write over its own rect"
        );
        assert!(
            share.holds(0, &far, 2),
            "a write over one card spoiled a capture that does not include it"
        );
    }

    /// A deeper chain than the snapshot has is a rebuild, not a join.
    #[test]
    fn a_deeper_chain_does_not_join_a_shallow_one() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        share.captured(0, card, 1);
        assert!(share.holds(0, &card, 1));
        assert!(!share.holds(0, &card, 3));
    }

    /// A nested capture reads its parent's content, which this ledger does not watch.
    #[test]
    fn a_nested_capture_is_never_shared() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        share.captured(1, card, 2);
        assert!(!share.holds(1, &card, 2));
    }
}
