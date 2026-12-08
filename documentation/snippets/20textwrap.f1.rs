// 20TextWrap.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            // a paragraph that wraps and clamps to the box
            <text w=240 wrap="wrap">"a long sentence that will wrap where the box ends"</text>
        
            // one line, however narrow — the box does not grow, the text does not wrap
            <text w=240 single-line>"a long sentence on exactly one line"</text>
        
            // a line budget, and what to do with what falls outside it
            <text w=240 max-lines=3 overflow="ellipsis">"a long sentence, clamped to three lines"</text>
        
            // balanced lines: the wrapper evens the ragged edge, at the cost of one extra pass
            <text w=240 wrap="balance">"a headline that should not end on a lonely word"</text>
        </g>
    }
}
