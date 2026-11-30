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
    let content = format!(
        "live append \u{00B7} select this line{}",
        "\u{00B7}".repeat(dots.get() as usize)
    );
    view! {
        <text
            s=14
            lh=20.0
            color={INK}
            w="fill"
            selectable
            selection_fill={selection_ink()}
            caret_fill={caret_ink()}
        >{content}</text>
    }
}
