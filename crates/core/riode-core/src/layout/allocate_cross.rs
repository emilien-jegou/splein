// Single responsibility: Cross-axis alignment and bounded allocation preserving explicit child sizes.

use crate::foundation::{Alignment, Size};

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
    let is_fixed = matches!(cross_size, Size::Fixed(_) | Size::Fit | Size::Percent(_));
    // Fold assigns like Fill (take the parent's content width, then fold
    // into it) while reporting min-content upstream.
    let stretches = is_fill || cross_size.is_fold();

    let content = match cross_size {
        Size::Fill | Size::Fold => (parent_cross - m_total).max(0.0),
        Size::Percent(ratio) if parent_cross.is_finite() => (parent_cross * ratio).max(0.0),
        Size::Fixed(value) => value.max(0.0),
        // A viewport unit resolves against the window, not the parent cross —
        // handled before allocation; a straggler behaves like `Fit`.
        Size::Vw(_) | Size::Vh(_) | Size::Vmin(_) | Size::Vmax(_) => intrinsic_cross.max(0.0),
        Size::Fit | Size::Percent(_) => intrinsic_cross.max(0.0),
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
}
