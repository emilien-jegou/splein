// Single responsibility: Main-axis flex distribution with iterative shrink and margin preservation.

use smallvec::SmallVec;

use super::imports::*;

/// Main-axis allocation plan: the space each item claims, the size each box gets inside it, and the
/// gap interval.
///
/// `sizes` is what the placement cursor advances by; `boxes` is what the item's own box occupies.
/// The two only differ for a box that asked for the line's leftover with `self-justify`, which is
/// exactly the box that has somewhere to be placed — and they are kept apart rather than derived at
/// the rect so that a single allocation cannot answer the two questions differently.
pub(crate) struct MainAllocPlan {
    pub(crate) sizes: SmallVec<[f32; 8]>,
    pub(crate) boxes: SmallVec<[f32; 8]>,
    pub(crate) gap_px: f32,
}

/// Index-aligned per-item inputs for one main-axis distribution.
pub(crate) struct MainAxisItems<'a> {
    /// Desired margin-box size of each item, outer margins included.
    pub(crate) desired: &'a [f32],
    /// Whether each item's main-axis sizing intent is a `fill` or a `fold`.
    pub(crate) is_fill: &'a [bool],
    /// The share of the free space each item's *size* states: `w="fill(2)"` is `2.0`, and an intent
    /// that takes no free space is `0.0`. A `fill` with no weight is already `1.0` here.
    pub(crate) weight: &'a [f32],
    /// Outer margin sum of each item along the main axis.
    pub(crate) margins: &'a [f32],
    /// Min-content margin-box floor of each item, before clamping by its desire.
    pub(crate) min_sizes: &'a [f32],
    /// The floor and ceiling each item's author stated (`min_w`/`max_w` on the main axis, margin box
    /// included). `None` — nobody stated any, so every item takes what its share gives it.
    pub(crate) stated: Option<&'a [Stated]>,
    /// Whether each item asked for the line's leftover (`self-justify`), which is how one box pushes
    /// itself to the end of a line without a spacer sibling. `None` — nobody asked.
    pub(crate) claims: Option<&'a [bool]>,
}

/// One item's author-stated bounds on its outer main size.
///
/// Kept apart from the content floor because the two are different promises. A content floor may be
/// clamped by the box's own stated size — a narrow box clips its text rather than swelling — while
/// `min_w` is the author saying the box is never narrower, so nothing clamps it. `min` wins over
/// `max`, the same rule [`Flex`](crate::foundation::Flex) applies to the box's own clamp.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Stated {
    pub(crate) min: f32,
    pub(crate) max: f32,
}

impl Stated {
    /// Nobody said anything: no floor, no ceiling.
    pub(crate) const NONE: Self = Self {
        min: 0.0,
        max: f32::INFINITY,
    };

    fn of(self) -> Self {
        // `min` wins, so the pair is turned into one the algorithm can trust.
        Self {
            min: self.min.max(0.0),
            max: self.max.max(self.min),
        }
    }
}

/// Allocates available main-axis space among flex siblings respecting shrink and margins.
///
/// Every item also keeps its `min-*: auto` content floor, so a demanding sibling cannot crush
/// another item's box to zero and silently remove its content from the display list.
pub(crate) fn allocate_main_axis(
    available_space: f32,
    gap_main: f32,
    distribution: Distribution,
    items: &MainAxisItems<'_>,
) -> MainAllocPlan {
    let count = items.desired.len();
    if count == 0 {
        return MainAllocPlan {
            sizes: SmallVec::new(),
            boxes: SmallVec::new(),
            gap_px: 0.0,
        };
    }

    let stated = resolve_stated(items);
    // A floor is the larger of what the content needs and what the author promised, so `min_w` beats
    // the "do not inflate past the desire" clamp that protects a narrow box's neighbours.
    let floors: SmallVec<[f32; 8]> = resolve_floors(items)
        .iter()
        .zip(stated.iter())
        .map(|(floor, stated)| floor.max(stated.min))
        .collect();
    let ceilings: SmallVec<[f32; 8]> = stated.iter().map(|stated| stated.max).collect();
    // `fold` states no weight of its own and still takes the space it is offered, so a fill-shaped
    // intent floors at one; anything else takes exactly what it stated, which is usually nothing.
    let weights: SmallVec<[f32; 8]> = (0..count)
        .map(|i| {
            if items.is_fill[i] {
                items.weight[i].max(1.0)
            } else {
                items.weight[i].max(0.0)
            }
        })
        .collect();
    let weight_sum: f32 = weights.iter().sum();
    let mut gap_px = gap_main.max(0.0);
    let total_fixed_gaps = (count - 1) as f32 * gap_px;
    // An item's size is its desire held inside its own bounds, so `min_w` raises it and `max_w`
    // lowers it *before* anyone divides the space — a box that states both a width and a ceiling
    // takes the ceiling, and its siblings see the room that leaves.
    let mut plan_sizes: SmallVec<[f32; 8]> = (0..count)
        .map(|i| items.desired[i].clamp(floors[i], ceilings[i]))
        .collect();

    if weight_sum > 0.0 && available_space.is_finite() {
        let explicit: f32 = (0..count)
            .filter(|i| weights[*i] <= 0.0)
            .map(|i| plan_sizes[i])
            .sum();
        let space = (available_space - total_fixed_gaps - explicit).max(0.0);
        for (index, share) in bounded_share(space, &weights, &floors, &ceilings)
            .iter()
            .enumerate()
        {
            if weights[index] > 0.0 {
                plan_sizes[index] = *share;
            }
        }
    }

    // The box each item keeps, taken before the line's leftover is handed out: an item that claims
    // the leftover is *allocated* more room, and its box is the size it asked for inside it. Only a
    // line that shrinks makes the two lists differ the other way, and it says so below.
    let mut boxes: SmallVec<[f32; 8]> = plan_sizes.clone();

    if available_space.is_finite() {
        let space_for_items = (available_space - total_fixed_gaps).max(0.0);
        let allocated: f32 = plan_sizes.iter().sum();
        if allocated < space_for_items {
            // The leftover goes to the items that asked for it, split evenly.
            //
            // A `fill` item already owns the line's free space, so it is never a claimant: the two
            // answers would disagree about who took it. Splitting evenly rather than by weight is
            // CSS's `margin: auto` — several boxes that each want the end of the line stand one
            // after the other, each having swallowed its share of the air between them.
            plan_sizes = hand_out_claim(plan_sizes, space_for_items - allocated, items, &weights);
        }
        let allocated: f32 = plan_sizes.iter().sum();
        if allocated > space_for_items {
            plan_sizes = distribute_shrink(space_for_items, &plan_sizes, &floors);
            // A line that had to give way hands each box the shrunk size: the shrink *is* the box,
            // and it leaves no slack for an alignment to move through.
            boxes = plan_sizes.clone();
        } else if weight_sum == 0.0
            && matches!(
                distribution,
                Distribution::SpaceBetween | Distribution::Around | Distribution::Evenly
            )
        {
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
        boxes,
        gap_px,
    }
}

/// Adds `free` to the items that claimed the line's leftover, evenly, and hands the plan back.
///
/// `weights` is read for the claimant test alone: an item whose share already states free space (a
/// `fill`) has no claim to make, because it was handed the leftover by the division above.
fn hand_out_claim(
    sizes: SmallVec<[f32; 8]>,
    free: f32,
    items: &MainAxisItems<'_>,
    weights: &[f32],
) -> SmallVec<[f32; 8]> {
    let Some(claims) = items.claims else {
        return sizes;
    };
    let claimants = (0..sizes.len())
        .filter(|i| claims.get(*i).copied().unwrap_or(false) && weights[*i] <= 0.0)
        .count();
    if claimants == 0 {
        return sizes;
    }
    let each = free.max(0.0) / claimants as f32;
    let mut sizes = sizes;
    for (index, size) in sizes.iter_mut().enumerate() {
        if claims.get(index).copied().unwrap_or(false) && weights[index] <= 0.0 {
            *size += each;
        }
    }
    sizes
}

/// What each item's author stated, and "nothing" where the list is absent or short.
fn resolve_stated(items: &MainAxisItems<'_>) -> SmallVec<[Stated; 8]> {
    match items.stated {
        Some(stated) => (0..items.desired.len())
            .map(|i| stated.get(i).copied().unwrap_or(Stated::NONE).of())
            .collect(),
        None => SmallVec::from_elem(Stated::NONE, items.desired.len()),
    }
}

/// Splits `space` over the weighted entries, saturating each at its bounds and handing back what a
/// saturated entry does not take.
///
/// The one distribution both a line of items and a stack of tracks run: an entry that reaches its
/// ceiling stops growing, an entry whose floor is above its proportional share takes the floor, and
/// either way the remainder is re-divided among the entries still free to move. `min` wins over
/// `max` by construction — a box asked to be at least 600 and at most 400 is 600, because the floor
/// is the bound a layout can honour without losing content.
///
/// Rounds stop as soon as nothing pins, so an unbounded line settles in two: the first divides, the
/// second confirms nothing moved. An entry only leaves the active set by pinning, so the loop cannot
/// run more times than there are entries — the cap guards a NaN space, not the algorithm.
pub(crate) fn bounded_share(
    space: f32,
    weights: &[f32],
    floors: &[f32],
    ceilings: &[f32],
) -> SmallVec<[f32; 8]> {
    let mut sizes: SmallVec<[f32; 8]> = SmallVec::from_slice(floors);
    for (index, weight) in weights.iter().enumerate() {
        if *weight <= 0.0 {
            sizes[index] = 0.0;
        }
    }
    let mut active: SmallVec<[usize; 8]> =
        (0..weights.len()).filter(|i| weights[*i] > 0.0).collect();
    let mut pool = space.max(0.0);
    for _ in 0..=weights.len() {
        if active.is_empty() {
            break;
        }
        let weight_sum: f32 = active.iter().map(|index| weights[*index]).sum();
        if weight_sum <= 0.0 {
            break;
        }
        // Every entry in a round shares the *same* pool: reading the running total instead gives
        // the first entry a share the second never sees, which is how two equal boxes end up
        // uneven.
        let round_pool = pool;
        let mut rest: SmallVec<[usize; 8]> = SmallVec::with_capacity(active.len());
        for &index in &active {
            let ceiling = ceilings[index].max(floors[index]);
            let share = round_pool * weights[index] / weight_sum;
            if share >= ceiling {
                sizes[index] = ceiling;
                pool = (pool - ceiling).max(0.0);
            } else if share <= floors[index] {
                sizes[index] = floors[index];
                pool = (pool - floors[index]).max(0.0);
            } else {
                sizes[index] = share;
                rest.push(index);
            }
        }
        let settled = rest.len() == active.len();
        active = rest;
        if settled {
            break;
        }
    }
    sizes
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

/// Takes the overflow off the items that can give, **in proportion to their size**.
///
/// This is CSS's shrink with the factor left at `1`: a box twice as wide gives twice as much, which
/// is what "shrink" means to anyone arriving from the web. The factor itself is gone — `shrink={0}`
/// was a multiplier where the model has a *floor*, and `shrink={0.5}` was a number with no
/// counterpart in a weighted size — so the box that must not give way states `min_w`, and the floor
/// is what stops it here.
///
/// The iteration is for the floors: an item that hits its own floor mid-round leaves the rest of the
/// overflow to the others, and only a second round can see the new proportion. Eight rounds is the
/// bound because each one is a re-division of a strictly smaller remainder, so it converges; a line
/// that cannot give at all breaks out on the first check.
fn distribute_shrink(avail: f32, desired: &[f32], floors: &[f32]) -> SmallVec<[f32; 8]> {
    let mut sizes: SmallVec<[f32; 8]> = desired.iter().copied().collect();
    let total_des: f32 = desired.iter().sum();
    let mut overflow = (total_des - avail).max(0.0);

    for _ in 0..8 {
        if overflow <= 0.001 {
            break;
        }
        // The weights are read before anything moves, so every item in a round shares the *same*
        // overflow and the same proportions. Reading the running total instead gave the first item
        // twice the share of the second, so two equal boxes split 120 px as 80/40 and needed rounds
        // to crawl back to even.
        let giving: SmallVec<[f32; 8]> = sizes
            .iter()
            .enumerate()
            .map(|(i, &size)| if size > floors[i] { size } else { 0.0 })
            .collect();
        let give_sum: f32 = giving.iter().sum();
        if give_sum <= 0.0 {
            break;
        }
        let round_overflow = overflow;
        for i in 0..sizes.len() {
            if giving[i] > 0.0 {
                let share = round_overflow * (giving[i] / give_sum);
                let new_size = (sizes[i] - share).max(floors[i]);
                overflow -= sizes[i] - new_size;
                sizes[i] = new_size;
            }
        }
    }
    sizes
}

#[cfg(test)]
#[path = "allocate_main_tests.rs"]
mod tests;
