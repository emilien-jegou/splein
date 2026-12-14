// Responsibility: Scroll-demo live-append line — a selectable run whose text grows under a held selection.

use super::chrome::*;
use riode::prelude::*;

/// A run whose text keeps growing on a timer.
///
/// It exists to show the two halves of one rule: a live selection keeps pointing at the same
/// characters across every append, so the band stays put while the line grows; and the periodic
/// reset back to zero dots is a *rewrite*, so the band drops instead of highlighting whatever
/// happens to sit at those offsets now.
#[component]
pub fn LiveAppendLine() -> impl IntoElement {
    let dots = use_signal(0u8);
    use_interval(0.6, move || dots.set((dots.get() + 1) % 8));
    // The read sits in the closure, so each tick rebuilds the line: a value would be formatted
    // once, when the body ran, and the run would never grow.
    let content = move || {
        format!(
            "live append \u{00B7} select this line{}",
            "\u{00B7}".repeat(dots.get() as usize)
        )
    };
    view! {
        <text
            fs=14
            lh=20.0
            color=INK
            w="fill"
            selectable
            selection-fill={selection_ink()}
            caret-fill={caret_ink()}
        >{content}</text>
    }
}

/// A row that leaves the tree and comes back.
///
/// This is the unmount case in miniature: the row dies on a timer, so its selection state dies with
/// it, and the engine files the span under the node's key before removing it. When the same key
/// returns, the span comes back — which is what a browser gets for free from a `Range` pointing at
/// DOM nodes nothing destroys.
#[component]
pub fn RemountLine() -> impl IntoElement {
    let shown = use_signal(true);
    use_interval(2.0, move || shown.set(!shown.get()));
    // A derived list, not a `Vec` read once: the keyed row has to see the list change to leave
    // the tree.
    let rows = shown.map(|shown| {
        if shown {
            vec!["remount \u{00B7} select this line, then let it blink out and back"]
        } else {
            Vec::new()
        }
    });
    view! {
        <col w="fill" h=20.0>
            for row in rows key=_ {
                <text
                    fs=14
                    lh=20.0
                    color=INK
                    w="fill"
                    selectable
                    selection-fill={selection_ink()}
                    caret-fill={caret_ink()}
                >{row}</text>
            }
        </col>
    }
}
