// 64PaintValues.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg64_F1_StageOrder() -> impl IntoElement {
    view! {
        <row gap=16 w="fill" h=160 place="center">
            // 1. shape: the geometry every later stage is clipped to
            <g w=120 h=88 shape="rounded 12pt 12pt 12pt 12pt" fill="#1C1C22" />

            // 2. + stroke: the outline lands on that geometry's edge
            <g w=120 h=88 shape="rounded 12pt 12pt 12pt 12pt" fill="#1C1C22" stroke="2 #3F3F46" />

            // 3. + shadow: under the surface, above the shape
            <g w=120 h=88 shape="rounded 12pt 12pt 12pt 12pt" fill="#1C1C22" stroke="2 #3F3F46"
               shadow="0pt 8pt 24pt #00000066" />

            // 4. + mask: the surface is cut, the stroke and shadow above it are not
            <g w=120 h=88 shape="rounded 12pt 12pt 12pt 12pt" fill="#1C1C22" stroke="2 #3F3F46"
               shadow="0pt 8pt 24pt #00000066" mask="box(120, 60)" />
        </row>
    }
}
