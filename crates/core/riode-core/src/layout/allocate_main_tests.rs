// Responsibility: The main-axis allocator's table — weights, floors, stated bounds, and the shrink
// phase that pulls an overflowing line back into its container.

use super::*;

fn allocate(
    available: f32,
    desired: &[f32],
    is_fill: &[bool],
    weight: &[f32],
    min_sizes: &[f32],
) -> Plan {
    let margins = vec![0.0; desired.len()];
    let plan = allocate_main_axis(
        available,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired,
            is_fill,
            weight,
            margins: &margins,
            min_sizes,
            stated: None,
            claims: None,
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

/// The number a reader predicts from `w="fill(2)"`: the free space splits by weight, not evenly.
#[test]
fn fill_weights_split_the_free_space() {
    let plan = allocate(
        300.0,
        &[0.0, 0.0],
        &[false, false],
        &[1.0, 2.0],
        &[0.0, 0.0],
    );
    assert_eq!(plan.sizes(), &[100.0, 200.0]);
}

/// And the default is unchanged: two `fill`s still split evenly, because `fill` is `fill(1)`.
#[test]
fn two_fills_still_split_evenly() {
    let plan = allocate(300.0, &[0.0, 0.0], &[true, true], &[0.0, 0.0], &[0.0, 0.0]);
    assert_eq!(plan.sizes(), &[150.0, 150.0]);
    let raised = allocate(300.0, &[0.0, 0.0], &[true, true], &[1.0, 2.0], &[0.0, 0.0]);
    assert_eq!(
        raised.sizes(),
        &[100.0, 200.0],
        "a fill(2) beside a fill(1) takes two shares"
    );
}

/// A floor holds the size a box asked for while its sibling gives way — the "fixed sidebar in a
/// cramped row" case. This is what `shrink=0` used to spell, and the floor is the statement of it:
/// a minimum is a size the line may not cross, where a factor was a dial on a division.
#[test]
fn a_floor_holds_while_its_sibling_gives_way() {
    let plan = allocate(
        220.0,
        &[160.0, 160.0],
        &[false, false],
        &[0.0, 0.0],
        &[160.0, 0.0],
    );
    assert_eq!(plan.sizes(), &[160.0, 60.0]);
}

/// And a line of unequal boxes gives way **in proportion to their size**, which is CSS's rule with
/// the factor at one: the 300 px box takes three times the overflow the 100 px box takes.
#[test]
fn the_overflow_is_taken_in_proportion_to_size() {
    let plan = allocate(
        300.0,
        &[300.0, 100.0],
        &[false, false],
        &[0.0, 0.0],
        &[0.0, 0.0],
    );
    assert_eq!(plan.sizes(), &[225.0, 75.0], "400 over by 100: 75/25");
}

/// An item that states no `fill` takes nothing even when there is room: a share is asked for, never inferred.
#[test]
fn a_weightless_item_takes_no_free_space() {
    let plan = allocate(
        500.0,
        &[100.0, 0.0],
        &[false, false],
        &[0.0, 0.0],
        &[0.0, 0.0],
    );
    assert_eq!(plan.sizes(), &[100.0, 0.0]);
}

#[test]
fn a_weighted_sibling_does_not_disable_shrink_for_the_line() {
    let plan = allocate(
        100.0,
        &[300.0, 0.0],
        &[false, true],
        &[0.0, 1.0],
        &[0.0, 0.0],
    );
    assert_eq!(plan.sizes(), &[100.0, 0.0]);
}

#[test]
fn space_between_distributes_free_space_when_no_share_consumed_it() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        300.0,
        0.0,
        Distribution::SpaceBetween,
        &MainAxisItems {
            desired: &[50.0, 50.0],
            is_fill: &[false, false],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[0.0, 0.0],
            stated: None,
            claims: None,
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
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[80.0, 0.0],
            is_fill: &[false, true],
            weight: &[0.0, 1.0],
            margins: &margins,
            min_sizes: &[20.0, 40.0],
            stated: None,
            claims: None,
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[60.0, 40.0]);
}

/// A ceiling on one `fill` hands its surplus to the other instead of leaving a hole where the box
/// stopped. This is the case the rect clamp used to get wrong: both children took 300 and the bounded
/// one was clamped afterwards, so 150 px of the line went unallocated.
#[test]
fn a_ceiling_on_a_fill_gives_the_rest_to_its_sibling() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        600.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[0.0, 0.0],
            is_fill: &[true, true],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[0.0, 0.0],
            stated: Some(&[
                Stated {
                    min: 0.0,
                    max: 150.0,
                },
                Stated::NONE,
            ]),
            claims: None,
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[150.0, 450.0]);
}

/// A box that states a width *and* a ceiling takes the ceiling, and its sibling sees the room that
/// leaves — the ceiling is not a post-hoc trim of a wider slot.
#[test]
fn a_ceiling_bounds_a_stated_width_before_the_space_is_divided() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        600.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[500.0, 0.0],
            is_fill: &[false, true],
            weight: &[0.0, 1.0],
            margins: &margins,
            min_sizes: &[0.0, 0.0],
            stated: Some(&[
                Stated {
                    min: 0.0,
                    max: 200.0,
                },
                Stated::NONE,
            ]),
            claims: None,
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[200.0, 400.0]);
}

/// `min_w` is a floor the author stated, so the box holds it and its sibling takes what is left —
/// not the other way round.
#[test]
fn an_authored_floor_holds_above_a_share() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        400.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[0.0, 0.0],
            is_fill: &[true, true],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[0.0, 0.0],
            stated: Some(&[
                Stated {
                    min: 280.0,
                    max: f32::INFINITY,
                },
                Stated::NONE,
            ]),
            claims: None,
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[280.0, 120.0]);
}

/// An authored floor beats an authored ceiling, the same rule `Flex` applies: a box asked to be at
/// least 300 and at most 100 is 300, because the floor is the one a layout can honour.
#[test]
fn an_authored_floor_wins_over_an_authored_ceiling() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        600.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[0.0, 0.0],
            is_fill: &[true, true],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[0.0, 0.0],
            stated: Some(&[
                Stated {
                    min: 300.0,
                    max: 100.0,
                },
                Stated::NONE,
            ]),
            claims: None,
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[300.0, 300.0]);
}

/// A box that asks for the line's leftover gets all of it, and the sibling that placed it keeps the
/// slot it was given. This is the whole point of the prop: a row of buttons with one pushed to the
/// end, without a spacer `<g w="fill" />` standing in for it.
#[test]
fn a_claimant_takes_the_line_leftover_and_leaves_its_sibling_where_it_was() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        300.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[50.0, 50.0],
            is_fill: &[false, false],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[50.0, 50.0],
            stated: None,
            claims: Some(&[false, true]),
        },
    );
    assert_eq!(
        plan.sizes.as_slice(),
        &[50.0, 250.0],
        "the claim owns the air"
    );
    assert_eq!(
        plan.boxes.as_slice(),
        &[50.0, 50.0],
        "and the box it draws is the size it asked for"
    );
}

/// A `fill` already owns the free space by weight, so it never claims it as well: the two answers
/// would disagree about who took the air, and the claimant would get nothing while every `fill`
/// sibling grew.
#[test]
fn a_fill_is_never_a_claimant() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        300.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[0.0, 50.0],
            is_fill: &[true, false],
            weight: &[1.0, 0.0],
            margins: &margins,
            min_sizes: &[0.0, 50.0],
            stated: None,
            claims: Some(&[true, false]),
        },
    );
    assert_eq!(
        plan.sizes.as_slice(),
        &[250.0, 50.0],
        "the weighted box takes the free space and the claim has nothing to add"
    );
}

/// Two claimants split the air between them, which is CSS's `margin: auto` on both boxes: each
/// swallows its share and the pair fans out across the line.
#[test]
fn two_claimants_split_the_leftover() {
    let margins = [0.0, 0.0];
    let plan = allocate_main_axis(
        300.0,
        0.0,
        Distribution::Start,
        &MainAxisItems {
            desired: &[20.0, 20.0],
            is_fill: &[false, false],
            weight: &[0.0, 0.0],
            margins: &margins,
            min_sizes: &[20.0, 20.0],
            stated: None,
            claims: Some(&[true, true]),
        },
    );
    assert_eq!(plan.sizes.as_slice(), &[150.0, 150.0]);
    assert_eq!(plan.boxes.as_slice(), &[20.0, 20.0]);
}
