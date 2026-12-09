// 10Transitions.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let soft = Spring::from_feel(0.4, 0.6).expect("a 600 ms spring with 40 % bounce");
    // it is the spring `transition!("spring:bounce=0.4:duration=0.6")` names — one
    // conversion, so the two spellings cannot drift into different springs.
    let card = soft.transition();
    };
}
