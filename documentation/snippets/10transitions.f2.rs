// 10Transitions.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let snappy = transition!("spring:snappy");                       // a named spring
    let soft   = transition!("spring:bounce=0.4:duration=0.6");      // design terms
    let timed  = transition!("ease-out 250ms");                      // curve + duration
    let curve  = transition!("cubic-bezier(0.4, 0, 0.2, 1) 250ms");  // a custom curve
    };
}
