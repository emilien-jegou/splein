// Responsibility: The page's usage block, compiled and mounted exactly as the page writes it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime};

mod page {
    use super::*;
    use riode_core::dsl::element::IntoElement;
    use riode_icons_hugeicons::*;
    use riode_macros::component;
    use riode_primitives_macros::view;

    /// The usage block from the crate's README, character for character.
    #[component]
    pub fn Mark() -> impl IntoElement {
        view! {
            <row gap=8 items="center">
                <Icon i="minus-sign" size=20.0 />
                <Icon i="delete-02" size=32.0 tint=0xE5484D />
            </row>
        }
    }
}

#[test]
fn the_readme_usage_block_mounts() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    cx.enter_keyed("page", || {
        use riode_core::dsl::element::IntoElement;
        let _element = page::Mark().into_element();
    });
    runtime.borrow_mut().end_build_window(true);
}
