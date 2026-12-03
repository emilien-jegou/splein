// Single responsibility: Main-axis flex distribution with iterative shrink and margin preservation.

use smallvec::SmallVec;

use crate::foundation::{Distribution, Gap};

/// Main-axis allocation plan containing resolved item sizes and gap interval.
pub struct MainAllocPlan {
    pub sizes: SmallVec<[f32; 8]>,
    pub gap_px: f32,
}

/// Index-aligned per-item inputs for one main-axis distribution.
pub struct MainAxisItems<'a> {
    /// Desired margin-box size of each item, outer margins included.
    pub desired: &'a [f32],
    /// Whether each item's main-axis sizing intent is `Size::Fill`.
    pub is_fill: &'a [bool],
    /// Share of the free space each item takes: `fill` is `1.0`, and `grow` is the multiplier.
    pub grow: &'a [f32],
    /// Shrink factor of each item.
    pub shrink: &'a [f32],
    /// Outer margin sum of each item along the main axis.
    pub margins: &'a [f32],
    /// Min-content margin-box floor of each item, before clamping by its desire.
    pub min_sizes: &'a [f32],
}

/// Allocates available main-axis space among flex siblings respecting shrink and margins.
///
/// Every item also keeps its `min-*: auto` content floor, so a demanding sibling cannot crush
/// another item's box to zero and silently remove its content from the display list.
pub fn allocate_main_axis(
    available_space: f32,
    gap: Gap,
    distribution: Distribution,
    items: &MainAxisItems<'_>,
) -> MainAllocPlan {
    let count = items.desired.len();
    if count == 0 {
        return MainAllocPlan {
            sizes: SmallVec::new(),
            gap_px: 0.0,
        };
    }

    let floors = resolve_floors(items);
    let weights: SmallVec<[f32; 8]> = (0..count)
        .map(|i| if items.is_fill[i] { items.grow[i].max(1.0) } else { items.grow[i].max(0.0) })
        .collect();
    let weight_sum: f32 = weights.iter().sum();
    let mut gap_px = gap.main_px();
    let total_fixed_gaps = (count - 1) as f32 * gap_px;
    let mut plan_sizes: SmallVec<[f32; 8]> = items.desired.iter().copied().collect();

    if weight_sum > 0.0 && available_space.is_finite() {
        let fixed_sum: f32 = items
            .desired
            .iter()
            .enumerate()
            .filter(|(i, _)| weights[*i] <= 0.0)
            .map(|(_, s)| *s)
            .sum();
        let remaining_for_fills = (available_space - total_fixed_gaps - fixed_sum).max(0.0);
        for i in 0..count {
            if weights[i] > 0.0 {
                let share = remaining_for_fills * weights[i] / weight_sum;
                plan_sizes[i] = share.max(floors[i]);
            }
        }
    }

    if available_space.is_finite() {
        let space_for_items = (available_space - total_fixed_gaps).max(0.0);
        let allocated: f32 = plan_sizes.iter().sum();
        if allocated > space_for_items {
            plan_sizes = distribute_shrink(space_for_items, &plan_sizes, items.shrink, &floors);
        } else if weight_sum == 0.0 && matches!(distribution, Distribution::SpaceBetween | Distribution::Around | Distribution::Evenly) {
            // Every distributing mode bakes the free space into the gap: the
            // placement cursor handles the end-half-gaps (`Around`) and the
            // leading gap (`Evenly`), so the allocator only spaces the items.
            let slots = match distribution {
                Distribution::SpaceBetween => count.saturating_sub(1),
                Distribution::Around | Distribution::Evenly => count,
                _ => 0,
            };
            gap_px = if slots > 0 {
                (available_space - allocated) / slots as f32
            } else {
                0.0
            };
        }
    }

    MainAllocPlan {
        sizes: plan_sizes,
        gap_px,
    }
}

/// Clamps each content floor so it can protect content without ever inflating a box past its desire.
fn resolve_floors(items: &MainAxisItems<'_>) -> SmallVec<[f32; 8]> {
    (0..items.desired.len())
        .map(|i| {
            let margin_box = items.margins[i].max(0.0);
            let content_floor = items.min_sizes[i].max(margin_box);
            // A `Fill` item has no meaningful desire of its own, so its content governs directly.
            if items.is_fill[i] {
                content_floor
            } else {
                content_floor.min(items.desired[i].max(margin_box))
            }
        })
        .collect()
}

fn distribute_shrink(
    avail: f32,
    desired: &[f32],
    shrinks: &[f32],
    floors: &[f32],
) -> SmallVec<[f32; 8]> {
    let mut sizes: SmallVec<[f32; 8]> = desired.iter().copied().collect();
    let total_des: f32 = desired.iter().sum();
    let mut overflow = (total_des - avail).max(0.0);
    eprintln!("DBG distribute_shrink overflow={overflow} shrinks={shrinks:?} floors={floors:?}");

    for _ in 0..8 {
        if overflow <= 0.001 {
            break;
        }
        let shrink_sum: f32 = sizes
            .iter()
            .enumerate()
            .filter(|(i, &s)| s > floors[*i] && shrinks[*i] > 0.0)
            .map(|(i, _)| shrinks[i])
            .sum();
        if shrink_sum <= 0.0 {
            break;
        }

        // Every item in a round shares the *same* overflow. Reading the running total instead gave
        // the first item twice the share of the second, so two equal boxes split 120 px of overflow
        // as 80/40 and needed rounds to crawl back to even.
        let round_overflow = overflow;
        for i in 0..sizes.len() {
            if sizes[i] > floors[i] && shrinks[i] > 0.0 {
                let share = round_overflow * (shrinks[i] / shrink_sum);
                let new_size = (sizes[i] - share).max(floors[i]);
                let actual_shrink = sizes[i] - new_size;
                sizes[i] = new_size;
                overflow -= actual_shrink;
            }
        }
    }
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::Gap;

    fn allocate(
        available: f32,
        desired: &[f32],
        is_fill: &[bool],
        grow: &[f32],
        shrink: &[f32],
        min_sizes: &[f32],
    ) -> Plan {
        let margins = vec![0.0; desired.len()];
        let plan = allocate_main_axis(
            available,
            Gap::Fixed(0.0),
            Distribution::Start,
            &MainAxisItems {
                desired,
                is_fill,
                grow,
                shrink,
                margins: &margins,
                min_sizes,
            },
        );
        Plan(plan.sizes.to_vec())
    }

    struct Plan(Vec<f32>);

    impl Plan {
        fn sizes(&self) -> &[f32] {
            &self.0
        }
    }

    /// The number a reader predicts from `grow`: the free space splits by weight, not evenly.
    #[test]
    fn grow_weights_split_the_free_space() {
        let plan = allocate(300.0, &[0.0, 0.0], &[false, false], &[1.0, 2.0], &[1.0, 1.0], &[0.0, 0.0]);
        assert_eq!(plan.sizes(), &[100.0, 200.0]);
    }

    /// And the default is unchanged: two `fill`s still split evenly, because a fill is a grow of one.
    #[test]
    fn two_fills_still_split_evenly() {
        let plan = allocate(300.0, &[0.0, 0.0], &[true, true], &[0.0, 0.0], &[1.0, 1.0], &[0.0, 0.0]);
        assert_eq!(plan.sizes(), &[150.0, 150.0]);
        let raised = allocate(
            300.0,
            &[0.0, 0.0],
            &[true, true],
            &[1.0, 2.0],
            &[1.0, 1.0],
            &[0.0, 0.0],
        );
        assert_eq!(raised.sizes(), &[100.0, 200.0], "a fill with grow=2 takes two shares");
    }

    /// `shrink=0` holds the size it asked for while its sibling gives way — the "fixed sidebar in a
    /// cramped row" case, which had no spelling before.
    #[test]
    fn a_zero_shrink_item_holds_while_its_sibling_gives_way() {
        let plan = allocate(
            220.0,
            &[160.0, 160.0],
            &[false, false],
            &[0.0, 0.0],
            &[0.0, 1.0],
            &[0.0, 0.0],
        );
        assert_eq!(plan.sizes(), &[160.0, 60.0]);
    }

    /// A non-growable item takes nothing even when there is room: `grow` is a request, not a hint.
    #[test]
    fn a_zero_grow_item_takes_no_free_space() {
        let plan = allocate(
            500.0,
            &[100.0, 0.0],
            &[false, false],
            &[0.0, 0.0],
            &[1.0, 1.0],
            &[0.0, 0.0],
        );
        assert_eq!(plan.sizes(), &[100.0, 0.0]);
    }

    #[test]
    fn growing_sibling_does_not_disable_shrink_for_the_line() {
        let plan = allocate(
            100.0,
            &[300.0, 0.0],
            &[false, true],
            &[0.0, 1.0],
            &[1.0, 1.0],
            &[0.0, 0.0],
        );
        assert_eq!(plan.sizes(), &[100.0, 0.0]);
    }

    #[test]
    fn space_between_distributes_free_space_when_growth_did_not_consume_it() {
        let margins = [0.0, 0.0];
        let plan = allocate_main_axis(
            300.0,
            Gap::Fixed(0.0),
            Distribution::SpaceBetween,
            &MainAxisItems {
                desired: &[50.0, 50.0],
                is_fill: &[false, false],
                grow: &[0.0, 0.0],
                shrink: &[1.0, 1.0],
                margins: &margins,
                min_sizes: &[0.0, 0.0],
            },
        );

        assert_eq!(plan.sizes.as_slice(), &[50.0, 50.0]);
        assert_eq!(plan.gap_px, 200.0);
    }

    #[test]
    fn fill_floor_overflow_is_rebalanced_without_crushing_the_floor() {
        let margins = [0.0, 0.0];
        let plan = allocate_main_axis(
            100.0,
            Gap::Fixed(0.0),
            Distribution::Start,
            &MainAxisItems {
                desired: &[80.0, 0.0],
                is_fill: &[false, true],
                grow: &[0.0, 1.0],
                shrink: &[1.0, 1.0],
                margins: &margins,
                min_sizes: &[20.0, 40.0],
            },
        );
        assert_eq!(plan.sizes.as_slice(), &[60.0, 40.0]);
    }
}
