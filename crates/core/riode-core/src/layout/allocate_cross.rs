// Single responsibility: Cross-axis alignment and bounded allocation preserving explicit child sizes.

use super::imports::*;

/// Resolves a child's final cross-axis content size and offset from its sizing intent.
///
/// The cross axis is orthogonal to flex distribution: for a vertical container it is
/// width (which governs content wrapping), for a horizontal container it is height. The
/// returned content size excludes margins; the offset includes the start margin.
#[derive(Clone, Copy)]
pub(crate) struct CrossMargins {
    pub(crate) start: f32,
    pub(crate) end: f32,
}

/// The alignment one child is placed with: its own `self-align` when it states one, the container's
/// `items=` otherwise.
///
/// One function rather than an `unwrap_or` at each call site, because every site asks the same
/// question of the same two fields — the item's, then the container's — and a site added later would
/// otherwise have to guess which order they win in.
pub(crate) fn child_alignment(arena: &TreeArena, child: NodeId, container: Alignment) -> Alignment {
    arena.get(child).style.self_align.unwrap_or(container)
}

/// The main-axis half of [`child_alignment`]: what one child states about its *own* placement along
/// the flow, or `None` when it states nothing and starts where the allocator put it.
///
/// `Option` rather than an alignment, because there is no container prop to fall back to: the main
/// axis is distributed by `justify` (a `Distribution`, and the wrong vocabulary for one box), so a
/// child that says nothing has said nothing.
pub(crate) fn child_justification(arena: &TreeArena, child: NodeId) -> Option<Alignment> {
    arena.get(child).style.self_justify
}

#[derive(Clone, Copy)]
pub(crate) struct CrossFlags {
    pub(crate) fixed: bool,
    pub(crate) fill: bool,
}

pub(crate) fn resolve_child_cross(
    alignment: Alignment,
    parent_cross: f32,
    cross_size: Size,
    intrinsic_cross: f32,
    margins: CrossMargins,
) -> (f32, f32) {
    let m_total = margins.start + margins.end;
    let is_fill = cross_size.is_fill();
    // The one place an unstated size and a stated `fit` part ways: `stretch` fills what nobody
    // stated, and leaves alone what the author did state — `h="fit"` is a box saying its content
    // decides. Everything else here treats the two identically (see `measures_content`).
    let is_fixed = matches!(cross_size, Size::Fixed(_) | Size::Fit | Size::Percent(_));
    // Fold assigns like Fill (take the parent's content width, then fold
    // into it) while reporting min-content upstream.
    let stretches = is_fill || cross_size.is_fold();

    let content = match cross_size {
        Size::Fill { .. } | Size::Fold => (parent_cross - m_total).max(0.0),
        Size::Percent(ratio) if parent_cross.is_finite() => (parent_cross * ratio).max(0.0),
        Size::Fixed(value) => value.max(0.0),
        // A viewport unit resolves against the window, not the parent cross —
        // handled before allocation; a straggler behaves like `Fit`.
        Size::Vw(_) | Size::Vh(_) | Size::Vmin(_) | Size::Vmax(_) => intrinsic_cross.max(0.0),
        // The three content words all arrive as the measurement their own size asked for: `fit(min)`
        // and `fit(max)` are resolved by `desired.rs` before this sees them, so the intrinsic here is
        // already the right end of the content.
        Size::Auto | Size::Fit | Size::FitMin | Size::FitMax | Size::Percent(_) => {
            intrinsic_cross.max(0.0)
        }
    };

    let (alloc, offset) = resolve_cross_axis(
        alignment,
        parent_cross,
        content + m_total,
        margins,
        CrossFlags {
            fixed: is_fixed,
            fill: stretches,
        },
    );
    ((alloc - m_total).max(0.0), offset)
}

/// Where a box's margin box starts inside the main-axis space it was offered.
///
/// The slack is what the allocator handed the box minus what the box itself takes, and it is the
/// whole of the rule: a box that fills its share has zero and cannot move, which is why `fill` +
/// `self-justify` looks like the prop is ignored. `Stretch` and `Start` are the same answer here
/// because there is nothing left to stretch into — the box already states its own size.
pub(crate) fn justified_offset(justify: Option<Alignment>, allocation: f32, outer: f32) -> f32 {
    let slack = (allocation - outer).max(0.0);
    match justify {
        Some(Alignment::Center) => slack * 0.5,
        Some(Alignment::End) => slack,
        _ => 0.0,
    }
}

/// The margin-box main size a box's *own* intent states inside the space it was offered.
///
/// The main-axis twin of [`resolve_child_cross`]'s content arm, with the one difference a cell
/// states: an intent that measures its content reads the space it was offered, because inside a
/// tight cell "as wide as the content" and "as wide as the cell" are one width — the same rule
/// `aspect_fit_height` relies on. A stated number stays the box's own, so a `w=200` box in a `fill`
/// column is 200 wide and has something for `self-justify` to move it through.
pub(crate) fn own_main_size(intent: Size, offered: f32, margins: CrossMargins) -> f32 {
    let outer = match intent {
        Size::Fixed(value) => value.max(0.0),
        Size::Percent(ratio) if offered.is_finite() => (offered * ratio).max(0.0),
        // `Fill`, `Fold`, `Auto`, `Fit`, a viewport unit or a percent of an unbounded axis: the box
        // takes the whole space it was offered.
        _ => offered.max(0.0),
    };
    (outer + margins.start + margins.end).max(0.0)
}

/// Resolves cross-axis allocated dimension and coordinate offset within container bound.
pub(crate) fn resolve_cross_axis(
    alignment: Alignment,
    parent_cross: f32,
    child_outer_cross: f32,
    margins: CrossMargins,
    flags: CrossFlags,
) -> (f32, f32) {
    let CrossMargins {
        start: m_start,
        end: m_end,
    } = margins;
    let CrossFlags {
        fixed: child_is_fixed,
        fill: child_is_fill,
    } = flags;
    if child_is_fill && parent_cross.is_finite() {
        return (parent_cross, m_start);
    }

    match alignment {
        Alignment::Stretch if !child_is_fixed && parent_cross.is_finite() => {
            (parent_cross.max(child_outer_cross), m_start)
        }
        Alignment::Center if parent_cross.is_finite() => {
            let offset =
                ((parent_cross - child_outer_cross) * 0.5 + (m_start - m_end) * 0.5).max(m_start);
            (child_outer_cross, offset)
        }
        Alignment::End if parent_cross.is_finite() => {
            let offset = (parent_cross - child_outer_cross - m_end).max(m_start);
            (child_outer_cross, offset)
        }
        // A baseline is placed by the line's own pass (`layout/baseline.rs`), which gathers every
        // child's metric and then overrides exactly these offsets. Reaching this arm means the line
        // had no baseline to share — nothing in it publishes one — and the rule for that case is the
        // trailing edge: a box with no type sits on its bottom margin edge, which is the synthesized
        // baseline CSS uses for a replaced box.
        Alignment::Baseline | Alignment::BaselineLast if parent_cross.is_finite() => {
            let offset = (parent_cross - child_outer_cross - m_end).max(m_start);
            (child_outer_cross, offset)
        }
        _ => (child_outer_cross, m_start),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_and_fixed_sizes_both_describe_content_box() {
        let margins = CrossMargins {
            start: 10.0,
            end: 10.0,
        };
        let percent = resolve_child_cross(
            Alignment::Start,
            200.0,
            Size::Percent(0.5),
            0.0,
            margins,
        );
        let fixed = resolve_child_cross(
            Alignment::Start,
            200.0,
            Size::Fixed(100.0),
            0.0,
            margins,
        );

        assert_eq!(percent.0, fixed.0);
    }

    #[test]
    fn stretch_preserves_fit_content_size() {
        let (size, _) = resolve_child_cross(
            Alignment::Stretch,
            100.0,
            Size::Fit,
            20.0,
            CrossMargins {
                start: 0.0,
                end: 0.0,
            },
        );

        assert_eq!(size, 20.0);
    }

    /// The main-axis twin of the cross tests: the slack is what the allocator handed the box minus
    /// what the box takes, and a box that fills its share has none of it.
    #[test]
    fn a_justified_box_moves_through_the_room_it_was_given() {
        assert_eq!(justified_offset(Some(Alignment::Start), 300.0, 50.0), 0.0);
        assert_eq!(justified_offset(Some(Alignment::Center), 300.0, 50.0), 125.0);
        assert_eq!(justified_offset(Some(Alignment::End), 300.0, 50.0), 250.0);
        assert_eq!(
            justified_offset(Some(Alignment::Stretch), 300.0, 300.0),
            0.0,
            "a box that fills its share has nothing left to align against"
        );
        assert_eq!(justified_offset(None, 300.0, 50.0), 0.0, "nobody asked");
    }

    /// A track cell offers its width and the box decides how much of it to occupy — except that an
    /// intent which measures content reads the cell, because inside a tight cell the two are one
    /// width (`aspect_fit_height` relies on the same rule).
    #[test]
    fn a_cell_hands_its_width_to_a_stated_box_and_to_a_content_sized_one() {
        let margins = CrossMargins {
            start: 0.0,
            end: 0.0,
        };
        assert_eq!(own_main_size(Size::Fixed(100.0), 300.0, margins), 100.0);
        assert_eq!(own_main_size(Size::Percent(0.5), 300.0, margins), 150.0);
        for intent in [Size::Auto, Size::Fit, Size::Fold, Size::Fill { weight: 1 }] {
            assert_eq!(
                own_main_size(intent, 300.0, margins),
                300.0,
                "{intent:?} reads the cell it was offered"
            );
        }
        assert_eq!(
            own_main_size(
                Size::Fixed(100.0),
                300.0,
                CrossMargins {
                    start: 12.0,
                    end: 8.0
                }
            ),
            120.0,
            "the margin box is what the cell compares against"
        );
    }

    /// The one question a stated `fit` and an unstated size answer differently. `items="stretch"` is
    /// the container filling what nobody decided, which is `auto` in CSS and here; a box that wrote
    /// `h="fit"` has decided, and a stretch that overrode it would be a size silently changed by an
    /// alignment prop.
    #[test]
    fn stretch_fills_the_unstated_size_and_leaves_a_stated_fit() {
        let margins = CrossMargins {
            start: 0.0,
            end: 0.0,
        };
        let (auto, auto_offset) =
            resolve_child_cross(Alignment::Stretch, 100.0, Size::Auto, 20.0, margins);
        assert_eq!(
            (auto, auto_offset),
            (100.0, 0.0),
            "`auto` is the container's to fill"
        );
        let (fit, fit_offset) =
            resolve_child_cross(Alignment::Stretch, 100.0, Size::Fit, 20.0, margins);
        assert_eq!(
            (fit, fit_offset),
            (20.0, 0.0),
            "`fit` is the box's own decision, so the stretch has nothing to add"
        );
    }
}
