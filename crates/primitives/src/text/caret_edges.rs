// Responsibility: Which byte offsets a caret may occupy in shaped text, and the step between them.

// The string and the shaper disagree about granularity. A grapheme boundary is where the *text*
// divides; a cluster is where the *glyphs* do, and a face that ligates makes the shaper coarser than
// the string — `"office"`'s `ffi` is three graphemes and one glyph — so a caret walking grapheme
// boundaries can land inside a cluster, where there is no position to draw it. Everything here works
// on the edges the shaper reports, and degrades to graphemes only when there is no layout to read.

use crate::text::layout::TextLayout;
use crate::text::selection::grapheme_boundaries;

/// Byte offsets the caret may occupy in `content`, as the shaper actually divided it.
///
/// Every cluster start the layout reports is an edge. A grapheme boundary is *dropped* when a single
/// cluster straddles it — the ligature case — and kept when it lies in a gap the shaper left, which is
/// what keeps a newline, that produces no glyph at all, a position the caret can stand on.
///
/// The list is sorted, starts at 0 and ends at `content.len()`, so [`cluster_step`] and
/// [`snap_to_edge`] can take it directly.
pub fn caret_edges(layout: &TextLayout, content: &str) -> Vec<usize> {
    let mut starts: Vec<usize> = layout
        .lines
        .iter()
        .flat_map(|line| line.glyphs.iter().map(|glyph| glyph.cluster))
        .filter(|&start| start <= content.len())
        .collect();
    starts.sort_unstable();
    starts.dedup();
    if starts.is_empty() {
        return grapheme_boundaries(content);
    }
    let mut edges = grapheme_boundaries(content);
    edges.retain(|&edge| !inside_one_cluster(content, &starts, edge));
    edges
}

/// Whether one cluster straddles `edge`, i.e. whether the shaper merged the two sides of it.
fn inside_one_cluster(content: &str, starts: &[usize], edge: usize) -> bool {
    let after = starts.partition_point(|&start| start <= edge);
    let (Some(&before), Some(&next)) = (starts.get(after.wrapping_sub(1)), starts.get(after)) else {
        return false;
    };
    // A cluster that starts here is a position, whatever follows it.
    if before == edge {
        return false;
    }
    // A gap spanning a line break is not one cluster: no glyph straddles a break, so both sides of it
    // are real positions. An offset the shaper reported that is not a char boundary leaves the edge
    // alone rather than panicking on the slice.
    match (content.get(before..edge), content.get(edge..next)) {
        (Some(left), Some(right)) => !left.contains('\n') && !right.contains('\n'),
        _ => false,
    }
}

/// The nearest edge to `offset`, for a position that is not one — a stored offset, or a span restored
/// across an edit. Ties take the earlier edge, so a click at the exact middle of a ligature lands where
/// a click at its start does.
pub fn snap_to_edge(edges: &[usize], offset: usize) -> usize {
    let Some(&first) = edges.first() else {
        return offset;
    };
    match edges.binary_search(&offset) {
        Ok(_) => offset,
        Err(at) => match (at.checked_sub(1).and_then(|i| edges.get(i)), edges.get(at)) {
            (Some(&lower), Some(&upper)) => {
                if offset - lower <= upper - offset {
                    lower
                } else {
                    upper
                }
            }
            (Some(&lower), None) => lower,
            _ => first,
        },
    }
}

/// Steps the caret to the next **shaper cluster** edge left (`dir < 0`) or right.
///
/// `move_grapheme` walks grapheme boundaries derived from the string; a face that ligates makes the
/// shaper's clusters coarser than the string's graphemes — `"fi"` is two graphemes and one glyph — so
/// a grapheme step can land the caret *inside* a cluster, where there is no position to draw. This
/// takes the edges the shaper actually reports, and the policy is the one every text field uses:
///
/// - stepping from an edge lands on the neighbouring edge;
/// - stepping from **inside** a cluster lands on the **nearer edge of travel** — its end when moving
///   forward, its start when moving backward — because that is the direction the caret was already
///   heading, and it costs the fewest positions;
/// - `edges` must be sorted, start at 0 and end at `content.len()`.
///
/// Pure over the edge list, so it is probe-able over a synthetic cluster table: no face has to
/// ligate for the policy to be testable, which is why this is separate from the move that reads it.
pub fn cluster_step(edges: &[usize], offset: usize, dir: i8) -> usize {
    let Some(&first) = edges.first() else {
        return 0;
    };
    let Some(&last) = edges.last() else {
        return 0;
    };
    let offset = offset.clamp(first, last);
    if dir < 0 {
        // Backward: the greatest edge strictly below `offset`; inside a cluster that is its start.
        edges.iter().rev().find(|&&edge| edge < offset).copied().unwrap_or(first)
    } else {
        // Forward: the least edge strictly above `offset`; inside a cluster that is its end.
        edges.iter().find(|&&edge| edge > offset).copied().unwrap_or(last)
    }
}
