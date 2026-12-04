// Responsibility: Proof that `<scroll axis=…>` is the viewport — the clip, the band, the four words,
// and the flow each one states.

use riode_core::dsl::IntoElement;
use riode_core::foundation::Direction;
use riode_elements_macros::view;

#[test]
fn the_axis_states_the_viewport_and_the_flow() {
    let def = view! { <scroll axis="vertical" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.scrollable, "a viewport is scrollable");
    assert!(
        def.clip.x && def.clip.y,
        "a viewport cuts both ways, whatever it may move along"
    );
    assert_eq!(
        def.layout.direction,
        Direction::Vertical,
        "axis is the content's main axis"
    );
}

#[test]
fn horizontal_is_a_row_that_scrolls() {
    let def = view! { <scroll axis="horizontal" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert_eq!(def.layout.direction, Direction::Horizontal);
    assert!(def.scrollable);
}

#[test]
fn both_is_a_page_that_pans_both_ways() {
    // The case that used to be a word with nothing behind it: `Both` matched an empty arm and left
    // the box exactly as `horizontal` had, with no way to say which way its content flows.
    let def = view! { <scroll axis="both" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.scrollable);
    assert!(def.clip.x && def.clip.y);
    assert_eq!(
        def.layout.direction,
        Direction::Vertical,
        "a page flows down and pans sideways"
    );
}

#[test]
fn none_clips_without_being_a_viewport() {
    // `axis="none"` is overflow hidden: the box still cuts its content, but owns no offset, no
    // damage rule and no rubber band — so it must not claim to be scrollable.
    let def = view! { <scroll axis="none" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.clip.x && def.clip.y, "it still clips");
    assert!(!def.scrollable, "but nothing may scroll it");
    assert_eq!(def.layout.direction, Direction::Horizontal, "`<g>`'s own flow");
}
