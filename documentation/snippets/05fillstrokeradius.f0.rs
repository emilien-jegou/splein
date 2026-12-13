// 05FillStrokeRadius.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

use riode::paint::props::{stroke_b, stroke_x};
use riode::{foundation::Measure, prelude::*};

fn Pg05_F0_separated() -> impl IntoElement {
    view! {
        <col>
            <g stroke-b="1 #33333A" h=44>"a row, with a rule under it"</g>
            <g stroke-b={(Measure::from(1.0), Color::hex(0x33333A))} h=44>"the same rule"</g>
            <row stroke-x="1 #33333A" gap=12>
                <g w=120 h=44 />
                <g w=120 h=44 />
            </row>
        </col>
    }
}
