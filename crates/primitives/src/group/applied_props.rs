// Responsibility: Turns a group's applied prop entries into the `(ORDER, NAME)` list the inspector prints.

// The builder sorts a clone of these entries in `resolve_paint` and throws it away — the sorted
// order is baked into *which* paint ends up in the bundle, and the provenance behind it does not
// survive. This keeps it, for the inspector only (`devtools`).
//
// A tie is the whole reason the list is worth showing: two props from different crates can share an
// `ORDER`, and then the *name* decides the layering. Nothing in the tag says that happened, so a
// surface can be reordered by a name nobody looked at. Marking the tie is what makes it visible.

use super::GroupPropEntry;
use riode_core::dsl::AppliedProp;

/// The `(ORDER, NAME)` list, in application order, with ties marked.
pub(super) fn applied(entries: &[GroupPropEntry]) -> Vec<AppliedProp> {
    let mut sorted: Vec<(u32, &'static str)> = entries
        .iter()
        .map(|entry| (entry.arm.order, entry.arm.name))
        .collect();
    sorted.sort_by_key(|(order, name)| (*order, *name));
    sorted
        .iter()
        .enumerate()
        .map(|(index, (order, name))| AppliedProp {
            order: *order,
            name,
            tied: overlaps(index.checked_sub(1), &sorted, *order)
                || overlaps(Some(index + 1), &sorted, *order),
        })
        .collect()
}

/// Whether the entry at `index`, when there is one, shares `order`.
fn overlaps(index: Option<usize>, sorted: &[(u32, &'static str)], order: u32) -> bool {
    index
        .and_then(|index| sorted.get(index))
        .is_some_and(|(other, _)| *other == order)
}
