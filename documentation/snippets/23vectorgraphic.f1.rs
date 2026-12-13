// 23VectorGraphic.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let spark = "M 0 12 L 20 4 L 40 16 L 60 2 L 80 12";

    view! {
        <col gap=8>
            <vec d={spark} stroke="2 #60A5FA" />                                  // solid
            <vec d={spark} stroke="2 #60A5FA dash(4 2)" />                        // dashed
            <vec d={spark} stroke="2 #60A5FA dash(4 2) offset(3)" />              // the dashes march
            <vec d={spark} stroke="3 #F472B6 dash(0.1 6) cap(round)" />           // a dotted line
        </col>
    }
}
