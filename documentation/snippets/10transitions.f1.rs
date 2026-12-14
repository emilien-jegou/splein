// 10Transitions.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    Transition::ease(0.25).linear();         // constant rate — the default
    Transition::ease(0.25).in_cubic();        // slow start, arriving at speed
    Transition::ease(0.25).out_cubic();       // fast start, decelerating into place
    Transition::ease(0.25).in_out_cubic();    // slow at both ends
    Transition::ease(0.25).out_quint();       // a sharper deceleration — a snap
    Transition::ease(0.25).in_out_quint();    // the symmetric quintic
    Transition::ease(0.25).out_expo();        // almost all of it at once, then a glide
    Transition::ease(0.25).curve(Ease::OutCubic);                    // a curve you hold
    Transition::ease(0.25).curve(Ease::curve(riode::anim::Curve { x1: 0.4, y1: 0.0, x2: 0.2, y2: 1.0 }));   // a custom bezier
    };
}
