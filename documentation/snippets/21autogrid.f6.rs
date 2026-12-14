// 21AutoGrid.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let rows = [("Design", "Ada", "2.4 MB"), ("Engineering", "Grace", "18 MB")];

    view! {
        <row cols="180pt | fill | 100pt" auto-rows=40 gap=1 w="fill">
            // The header is the first line of cells, not a special row.
            <g p=8><text>"Team"</text></g>
            <g p=8><text>"Owner"</text></g>
            <g p=8><text>"Size"</text></g>
            // The body follows in order: three cells fill a line, then placement wraps.
            for row in rows {
                <g p=8><text>{row.0}</text></g>
                <g p=8><text>{row.1}</text></g>
                <g p=8><text>{row.2}</text></g>
            }
        </row>
    }
}
