// Responsibility: The label block every lab card carries, so the page body stays a list of
// sized cards.

use riode::prelude::*;

const INK: u32 = 0x1B1F2A;
const MUTED: u32 = 0x5C6472;

/// A card's own text: what the implementation is and what its recipe does.
#[component]
pub fn CardText(title: &'static str, note: &'static str) -> impl IntoElement {
    view! {
        <g col w="fill" h="fill" p={16.0} gap={3.0}>
            <text s={12.0} weight={700} color={INK}>{title}</text>
            <text s={10.0} color={MUTED}>{note}</text>
        </g>
    }
}
