// Responsibility: Remembers what the root capture already holds this frame, so a card whose
// backdrop is already in it neither copies nor chains it again.

use super::imports::*;

/// What one snapshot holds, and as of when.
#[derive(Clone, Copy)]
struct Captured {
    /// The texture the copy landed in. Identity is *this*, not the nesting depth: the pool hands
    /// out a slot by `(size, chain depth)`, so two sibling cards with different blur radii read
    /// two different snapshots even though both capture at depth 0.
    slot: usize,
    /// Union of the rects copied into the snapshot since it was last invalidated.
    rect: ResolvedRect,
    /// Levels built over that snapshot: a joiner may ask for no more than this.
    mips: u32,
    /// How many writes the frame had made when `rect` became true.
    at: usize,
}

/// The shared capture: what the snapshots hold this frame, and the writes that would spoil it.
///
/// Twenty glass buttons over one wallpaper copy out and chain the same backdrop twenty times.
/// The work is not per button — the snapshot is surface-sized and the level chain is built over
/// it — so the copies are the *same copy*, and only the fact that each `BeginLayer` redoes it
/// costs. Sharing is sound under one condition, and it is about pixels rather than about geometry:
/// the snapshot must still hold, inside the region the card will sample, the pixels the frame
/// target holds now. That is why the ledger tracks writes and not boxes — two cards may share a
/// capture when nothing has painted between them, whether or not their rects overlap.
///
/// It is *not* sound to treat "the snapshot" as a thing a depth owns. The snapshot is a pooled
/// texture, and `LayerPool::acquire_backdrop` matches it on `(surface size, chain depth)`.
/// Two cards of different radii at depth 0 therefore capture into two different textures, so a
/// holder that answered by depth alone skipped its copy and sampled a texture nothing had written
/// — a zeroed or recycled one — which a dispersive lens reports as colour fringing far from the
/// page's own colours. Every entry is keyed by slot for that reason.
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
    /// Called for the damage before the first op, for every draw outside a layer, and for each
    /// composite that lands on the surface. The damage alone cannot stand for the draws: an op
    /// carries the *clip* as its scissor, not the damage, so a replayed chunk paints its whole op
    /// and not just the region that repainted.
    pub(crate) fn note_write(&mut self, rect: ResolvedRect) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        self.writes.push(rect);
    }

    /// Whether `slot` — the snapshot this layer will actually sample — already holds what it
    /// would capture.
    pub(crate) fn holds(&self, depth: usize, slot: usize, rect: &ResolvedRect, mips: u32) -> bool {
        if depth != 0 || rect.width <= 0.0 || rect.height <= 0.0 {
            return false;
        }
        let Some(Some(captured)) = self.depths.first() else {
            return false;
        };
        captured.slot == slot
            && captured.mips >= mips
            && captured.rect.contains_rect(rect)
            && !self.writes[captured.at.min(self.writes.len())..]
                .iter()
                .any(|write| write.intersects(rect))
    }

    /// Records that `rect` has just been copied into `slot` and `mips` levels built over it.
    pub(crate) fn captured(&mut self, depth: usize, slot: usize, rect: ResolvedRect, mips: u32) {
        if depth != 0 || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        if self.depths.is_empty() {
            self.depths.push(None);
        }
        let at = self.writes.len();
        let entry = match self.depths[0] {
            // The old area is still valid only if it is the same texture and nothing painted
            // inside it; otherwise this copy is the snapshot's whole truth.
            Some(previous)
                if previous.slot == slot
                    && !self.writes[previous.at.min(self.writes.len())..]
                        .iter()
                        .any(|write| write.intersects(&previous.rect)) =>
            {
                Captured {
                    slot,
                    rect: union(&previous.rect, &rect),
                    mips: previous.mips.max(mips),
                    at,
                }
            }
            _ => Captured {
                slot,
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
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(right - x)
        .height(bottom - y)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
        ResolvedRect::builder().x(x).y(y).width(w).height(h).build()
    }

    /// Two cards side by side: the second is served by the first's copy.
    #[test]
    fn a_second_card_joins_a_capture_nothing_has_painted_over() {
        let mut share = CaptureShare::new();
        share.note_write(rect(0.0, 0.0, 320.0, 200.0));
        let first = rect(20.0, 20.0, 60.0, 40.0);
        let second = rect(120.0, 20.0, 60.0, 40.0);

        assert!(!share.holds(0, 0, &first, 2));
        share.captured(0, 0, first, 2);
        assert!(share.holds(0, 0, &first, 2));
        // `second` is not inside the captured rect yet, even though nothing painted it.
        assert!(!share.holds(0, 0, &second, 2));
        // Its own copy widens what the snapshot holds, because nothing wrote since.
        share.captured(0, 0, second, 2);
        assert!(share.holds(0, 0, &first, 2));
        assert!(share.holds(0, 0, &second, 2));
    }

    /// A card whose radius gives it a shallower chain gets a *different* snapshot texture.
    ///
    /// The pool matches a snapshot on `(surface size, chain depth)`, so depth 0 is not one
    /// texture. Answering by depth alone let the second card skip its copy and sample a texture
    /// nothing had written — the colour fringing a lens reports for a backdrop it never got.
    #[test]
    fn a_different_chain_depth_is_a_different_snapshot() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        share.captured(0, 0, card, 3);
        assert!(share.holds(0, 0, &card, 3));
        assert!(
            !share.holds(0, 1, &card, 0),
            "a card read slot 1 after slot 0 was captured: nothing wrote slot 1"
        );
        // Its own copy in its own slot does not claim anything about slot 0, and must not
        // pretend slot 0's area is still good either.
        share.captured(0, 1, card, 0);
        assert!(!share.holds(0, 0, &card, 3));
        assert!(share.holds(0, 1, &card, 0));
    }

    /// A card that composites between two others spoils the region only where it lands.
    #[test]
    fn a_write_inside_the_rect_spoils_the_capture_and_only_there() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        let far = rect(200.0, 150.0, 40.0, 30.0);
        share.captured(0, 0, card, 2);
        share.captured(0, 0, far, 2);
        // A composite over the first card's box.
        share.note_write(card);
        assert!(
            !share.holds(0, 0, &card, 2),
            "a capture survived a write over its own rect"
        );
        assert!(
            share.holds(0, 0, &far, 2),
            "a write over one card spoiled a capture that does not include it"
        );
    }

    /// A deeper chain than the snapshot has is a rebuild, not a join.
    #[test]
    fn a_deeper_chain_does_not_join_a_shallow_one() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        share.captured(0, 0, card, 1);
        assert!(share.holds(0, 0, &card, 1));
        assert!(!share.holds(0, 0, &card, 3));
    }

    /// A nested capture reads its parent's content, which this ledger does not watch.
    #[test]
    fn a_nested_capture_is_never_shared() {
        let mut share = CaptureShare::new();
        let card = rect(20.0, 20.0, 60.0, 40.0);
        share.captured(1, 0, card, 2);
        assert!(!share.holds(1, 0, &card, 2));
    }
}
