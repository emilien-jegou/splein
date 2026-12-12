// Responsibility: Partitions a flow's children into lines by measured size.

// A wrapping container groups its main-axis desired sizes into lines: accumulate items plus the main
// gap until the next item would exceed the available space, then start a new line. An item wider than
// the space alone still occupies its own line (the allocator shrinks it to its min-content floor;
// residual overflow paints past the box, exactly like the single-line path).
//
// A *stated* track list used to partition here too, as consecutive groups of N children. It no longer
// does: a count says how many cells a band has, not which child lands in which cell, so that half
// moved to `layout/grid` where a span and a pinned coordinate can be read. What is left is the one
// measurement, and it is a pure function of numbers — nothing here touches the tree, which is why it
// is a file rather than a corner of the placement pass.

/// Index ranges (`start..end`) of children per line, in order.
pub(crate) fn plan_lines(desired: &[f32], avail: f32, gap_main: f32) -> Vec<(usize, usize)> {
    let mut lines: Vec<(usize, usize)> = Vec::new();
    if desired.is_empty() {
        return lines;
    }
    // Unbounded: no boundary exists, so everything is one line.
    if !avail.is_finite() {
        return vec![(0, desired.len())];
    }
    let avail = avail.max(0.0);
    let gap = gap_main.max(0.0);
    let mut start = 0usize;
    let mut width = 0.0_f32;
    for (i, d) in desired.iter().enumerate() {
        let add = if i == start {
            d.max(0.0)
        } else {
            gap + d.max(0.0)
        };
        // A non-empty line that would overflow commits before this item.
        // The `i == start` guard keeps an oversized loner on its own line.
        if i != start && width + add > avail + 0.001 {
            lines.push((start, i));
            start = i;
            width = d.max(0.0);
        } else {
            width += add;
        }
    }
    lines.push((start, desired.len()));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_breaks_before_the_child_that_would_overflow() {
        // avail 100, gap 8: 30+8+30+8+30 = 106 > 100 → [30,30] then [30] + [80]...
        let lines = plan_lines(&[30.0, 30.0, 30.0, 80.0], 100.0, 8.0);
        assert_eq!(lines, vec![(0, 2), (2, 3), (3, 4)]);
    }

    #[test]
    fn oversized_loner_keeps_own_line() {
        let lines = plan_lines(&[200.0, 20.0], 100.0, 8.0);
        assert_eq!(lines, vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn unbounded_is_single_line() {
        let lines = plan_lines(&[200.0, 300.0], f32::INFINITY, 8.0);
        assert_eq!(lines, vec![(0, 2)]);
    }

    #[test]
    fn empty_has_no_lines() {
        assert!(plan_lines(&[], 100.0, 8.0).is_empty());
    }
}
