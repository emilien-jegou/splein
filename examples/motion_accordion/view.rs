use riode::prelude::*;
use riode::reactive::use_transition;
use riode_primitives::props::{fill, opacity, rounded};

pub const HOT_TITLE: &str = "Aurora — Motion Accordion";
pub const HOT_WIDTH: u32 = 800;
pub const HOT_HEIGHT: u32 = 760;
pub const HOT_BG: u32 = 0xF4F5F7;

const INK: u32 = 0x202124;
const BODY: u32 = 0x666A73;

#[component]
fn AccordionItem(
    index: usize,
    title: &'static str,
    copy: &'static str,
    open: Signal<Option<usize>>,
) -> impl IntoElement {
    let is_open = open.map(move |current| current == Some(index));
    let height = use_transition(
        Transition::smooth(),
        is_open.clone().map(|active| if active { 154.0 } else { 58.0 }),
    );
    let reveal = use_transition(
        Transition::ease(180.ms(), Ease::OutCubic),
        is_open.map(|active| if active { 1.0 } else { 0.0 }),
    );
    let toggle = open;
    view! {
        <g
            col
            w="fill"
            h={height}
            rounded=12
            fill=0xFFFFFF
            clip
            on:click={{
                move |_| {
                    toggle.set(if toggle.get() == Some(index) { None } else { Some(index) });
                }
            }}
        >
            <g row w="fill" h=58 px=20 align_v="center" gap=12>
                <text s=15 w=600 color={INK}>{title}</text>
                <g w="fill" />
                <text s=14 color=0x777777>"⌄"</text>
            </g>
            <g col w="fill" h="fill" px=20 pb=18 opacity={reveal}>
                <text s=13 lh=20 color={BODY} w="fill">{copy}</text>
            </g>
        </g>
    }
}

#[component(name = "motion_accordion::Page")]
pub fn Page() -> impl IntoElement {
    let open = use_signal(Some(0usize));
    view! {
        <g col w="fill" h="fill" fill={HOT_BG} p=32 gap=20>
            <g col w="fill" gap=8>
                <text s=11 w=700 color=0x777777>"MOTION · ACCORDION"</text>
                <text s=27 w=700 color={INK}>"One panel open at a time."</text>
                <text s=14 color={BODY} w="fill">
                    "Each panel's height is driven by a spring and participates in layout."
                </text>
            </g>
            <g col w="fill" h="fill" gap=12>
                <AccordionItem
                    index={0}
                    title="What is Aurora?"
                    copy="A retained layout and compositor engine with a reactive view DSL."
                    open={open}
                />
                <AccordionItem
                    index={1}
                    title="Why does motion reflow?"
                    copy="The panel height is a live layout value, so every sibling follows it."
                    open={open}
                />
                <AccordionItem
                    index={2}
                    title="Where does the motion live?"
                    copy="In the component: a spring updates a signal that layout reads each frame."
                    open={open}
                />
                <AccordionItem
                    index={3}
                    title="How do springs settle?"
                    copy="A damped spring integrates toward its target and eventually reports settled."
                    open={open}
                />
            </g>
        </g>
    }
}
