// Responsibility: Proof that `<scroll axis=…>` is the viewport — clip, band, and one axis for
// both the scroll and the content.

use riode_core::dsl::IntoElement;
use riode_core::foundation::Direction;
use riode_elements_macros::view;

#[test]
fn the_axis_states_the_viewport_and_the_flow() {
    let def = view! { <scroll axis="vertical" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.scrollable, "a viewport is scrollable");
    assert_eq!(def.layout.direction, Direction::Vertical, "axis is the content's main axis");
}

#[test]
fn horizontal_is_a_row_that_scrolls() {
    let def = view! { <scroll axis="horizontal" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert_eq!(def.layout.direction, Direction::Horizontal);
    assert!(def.scrollable);
}
