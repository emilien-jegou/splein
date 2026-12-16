// Responsibility: The boards rail — the sidebar's list, its badges and its counts.

use riode::paint::props::{fill, rounded};
use riode::prelude::*;

use super::chrome::*;
use super::icons::Icon;

/// One rail entry: what it says, how it is marked, and what it counts.
struct Entry {
    label: &'static str,
    count: u32,
    tint: u32,
    icon: Icon,
    selected: bool,
}

/// The rail, in the order the screenshot has it.
const ENTRIES: [Entry; 5] = [
    Entry {
        label: "All Boards",
        count: 5,
        tint: 0x8FD3F0,
        icon: Icon::Stack,
        selected: true,
    },
    Entry {
        label: "Recents",
        count: 5,
        tint: 0xF6A93B,
        icon: Icon::Clock,
        selected: false,
    },
    Entry {
        label: "Shared",
        count: 0,
        tint: 0x2F6BF6,
        icon: Icon::Person,
        selected: false,
    },
    Entry {
        label: "Favorites",
        count: 0,
        tint: 0xE8422F,
        icon: Icon::Heart,
        selected: false,
    },
    Entry {
        label: "Recently Deleted",
        count: 1,
        tint: 0x9A9AA0,
        icon: Icon::Trash,
        selected: false,
    },
];

/// One rail row: a badge, a label, and a count that stays right whatever the label's length.
#[component]
fn Row(label: &'static str, count: u32, tint: u32, icon: Icon, selected: bool) -> impl IntoElement {
    let hover = use_signal(false);
    let wash = hover.map(move |over| match (selected, over) {
        (true, _) => Color::hex_alpha(0x000000, 0.06),
        (false, true) => Color::hex_alpha(0x000000, 0.035),
        (false, false) => Color::TRANSPARENT,
    });
    view! {
        <row
            w="fill"
            h=26.0
            rounded=7.0
            fill=wash
            items="center"
            px=6.0
            gap=9.0
            cursor="pointer"
            on:pointer-enter={move |_| hover.set(true)}
            on:pointer-leave={move |_| hover.set(false)}
        >
            <Badge tint=Color::hex(tint) icon=icon />
            <text fs=13.0 fw=500 color=INK>{label}</text>
            <g w="fill" />
            <text fs=12.0 fw=400 color=MUTED>{format!("{count}")}</text>
        </row>
    }
}

/// The sidebar: a heading and five rows, on the window's recessed surface.
#[component]
pub fn Sidebar() -> impl IntoElement {
    view! {
        <col w=RAIL_WIDTH h="fill" fill=RAIL py=10.0 px=8.0 gap=1 clip>
            <row h=24.0 items="center" px=6.0>
                <text fs=11.5 fw=600 color=MUTED>{"Boards"}</text>
            </row>
            {ENTRIES
                .iter()
                .map(|entry| {
                    view! {
                        <Row
                            label=entry.label
                            count=entry.count
                            tint=entry.tint
                            icon=entry.icon
                            selected=entry.selected
                        />
                    }
                })
                .collect::<Vec<_>>()}
        </col>
    }
}
