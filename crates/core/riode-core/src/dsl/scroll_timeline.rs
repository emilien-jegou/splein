// Responsibility: The scroll-driven timeline a box declares — the band, the pose it starts from,
// and the seek that turns a crossing fraction into the pose to paint.

use super::imports::Chain;
use super::presence::{faded_composite, scaled_about_centre, ExitTargets};
use riode_grammar::Finite;

/// A `from=` + `timeline=` pair, resolved: a motion whose playhead is the box's own travel
/// through the viewport.
///
/// This is the presence run's twin. `enter=` says "glide from this pose to where the box sits,
/// over this many seconds"; `from=` plus `timeline=` says the same thing with the clock replaced
/// by scroll position — so a reveal follows the reader's thumb instead of a deadline, and there is
/// no Rust at the call site for a designer to read around.
///
/// The pose is painted, never laid out: the offsets ride the transform and the fade rides the
/// composite, so the box's slot does not move and the progress it is measured by does not depend
/// on the pose it is drawing. That loop — a box measured through a transform it is itself
/// writing — is the one thing a scrub must never have.
#[derive(Clone, Debug)]
pub struct ScrollTimeline {
    /// Which slice of the crossing drives the motion.
    pub range: crate::anim::scroll_range::TimelineRange,
    /// The axes as they are at the *start* of the band; the box's own pose is the end.
    pub from: ExitTargets,
    /// The composite the fade is applied over, captured where the element's own paint is known.
    ///
    /// Without it a rebuild would fade what was already faded: the composite this type writes is
    /// read back as if it were declared.
    base_composite: Option<Chain>,
    /// What the last pose was a function of, so a still box costs no repaint
    /// and a still box whose declared transform changed does not.
    last: Option<Painted>,
}

/// The inputs a painted pose is a function of.
///
/// The seek fraction alone is not the input: the pose is the declared
/// `base_transform` multiplied by the offsets the fraction leaves, so a base that
/// changed under a stationary scroll position is a different pose. Keying the
/// cache on the fraction alone meant a reactive change to the declared transform
/// was never painted at a still offset — the box kept last crossing's pose until
/// the reader scrolled. The `NAN` sentinel went with it: `None` is "nothing
/// painted yet", which is a fact the cache can state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Painted {
    /// The fraction into the band the box sits at.
    seek: f32,
    /// The transform the pose was multiplied onto.
    base: crate::foundation::Transform,
}

impl PartialEq for ScrollTimeline {
    fn eq(&self, other: &Self) -> bool {
        self.range == other.range && self.from == other.from
    }
}

#[bon::bon]
impl ScrollTimeline {
    /// A declaration before it has been attached to a box's paint.
    pub fn new(range: crate::anim::scroll_range::TimelineRange, from: ExitTargets) -> Self {
        Self {
            range,
            from,
            base_composite: None,
            last: None,
        }
    }

    /// Parses the two attribute values — `from=` in the phase grammar, `timeline=` in the
    /// timeline grammar — the run-time twin of what the proc macro checks.
    ///
    /// `None` when either string is refused; the parsers have already said why through the same
    /// once-per-process channel `exit=` uses.
    pub fn parse(from: &str, timeline: &str) -> Option<Self> {
        let phases = riode_grammar::phases::parse_scrubbed(from)
            .map_err(|error| super::presence::warn_invalid("phase declaration", from, &error))
            .ok()?;
        let range = riode_grammar::timeline::parse(timeline)
            .map_err(|error| super::presence::warn_invalid("timeline", timeline, &error))
            .ok()?;
        Some(Self::new(
            crate::anim::scroll_range::TimelineRange::new(range),
            ExitTargets {
                opacity: phases.opacity.map(Finite::get),
                x: phases.x.map(Finite::get),
                y: phases.y.map(Finite::get),
                scale: phases.scale.map(Finite::get),
            },
        ))
    }

    /// Captures the composite the fade is applied over, and forgets the last fraction so the next
    /// step writes this frame's pose over the freshly declared paint.
    pub(crate) fn capture(&mut self, composite: Option<Chain>) {
        self.base_composite = composite;
        self.last = None;
    }

    /// The pose this box should paint at a crossing of `progress`, or `None` when it already
    /// painted it.
    ///
    /// `rect` sizes the band and places a scale about its centre; `viewport_h` sets the extent a
    /// `cover` band is measured against; `base_transform` is the box's declared transform, which
    /// the pose multiplies rather than replaces.
    #[builder]
    pub fn pose(
        &mut self,
        progress: f32,
        rect: crate::foundation::ResolvedRect,
        viewport_h: f32,
        base_transform: crate::foundation::Transform,
    ) -> Option<(Option<Chain>, crate::foundation::Transform)> {
        let seek = self.range.at(progress, rect.height, viewport_h);
        let painted = Painted {
            seek,
            base: base_transform,
        };
        if self.last == Some(painted) {
            return None;
        }
        self.last = Some(painted);
        // At the end of the band the box sits at its own pose; at the start it sits `rest` of the
        // way back from it. One number drives every axis so they cannot drift apart.
        let rest = 1.0 - seek;
        let alpha = self.from.opacity.map(|from| from + (1.0 - from) * seek);
        let composite = alpha.map(|alpha| faded_composite(&self.base_composite, alpha));
        let dx = self.from.x.map(|from| from * rest).unwrap_or(0.0);
        let dy = self.from.y.map(|from| from * rest).unwrap_or(0.0);
        let mut transform =
            base_transform.multiply(&crate::foundation::Transform::from_translation(dx, dy));
        if let Some(from) = self.from.scale {
            // The same rule as the clocked phase: `from` of the way back from full size, so the
            // box is drawn small at the top of the band and lands at its own size.
            transform = transform.multiply(&scaled_about_centre(from + (1.0 - from) * seek, rect));
        }
        Some((composite, transform))
    }
}

#[cfg(test)]
#[path = "scroll_timeline_tests.rs"]
mod tests;
