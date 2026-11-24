use riode::prelude::*;
use riode::reactive::use_transition;
use riode_primitives::props::{fill, rounded};

pub const HOT_TITLE: &str = "Aurora — Motion Reorder";
pub const HOT_WIDTH: u32 = 760;
pub const HOT_HEIGHT: u32 = 660;
pub const HOT_BG: u32 = 0xF4F5F7;

#[component]
fn Row(
    id: usize,
    label: &'static str,
    number: &'static str,
    accent: Color,
    order: Signal<Vec<usize>>,
) -> impl IntoElement {
    let target = order.map(move |items| {
        let current = items.iter().position(|item| *item == id).unwrap_or(id);
        (current as f32 - id as f32) * 72.0
    });
    let offset = use_transition(Transition::smooth(), target);
    let transform = offset.map(|y| Transform::from_translation(0.0, y));
    let reorder = order;
    view! {
        <g
            row
            w="fill"
            h=64
            rounded=10
            fill=0xFFFFFF
            px=16
            gap=14
            align_v="center"
            transform={transform}
            on:click={{
                move |_| {
                    let mut items = reorder.get();
                    if let Some(position) = items.iter().position(|item| *item == id) {
                        if position + 1 < items.len() {
                            items.swap(position, position + 1);
                            reorder.set(items);
                        }
                    }
                }
            }}
        >
            <g w=4 h=32 rounded=2 fill={accent} />
            <text s=14 w=600 color=0x202124>{label}</text>
            <g w="fill" />
            <text s=11 color=0x888888>{number}</text>
            <text s=16 color=0x888888>"⠿"</text>
        </g>
    }
}

#[component(name = "motion_reorder::Page")]
pub fn Page() -> impl IntoElement {
    let order = use_signal(vec![0usize, 1, 2, 3, 4]);
    view! {
        <g col w="fill" h="fill" fill={HOT_BG} p=32 gap=20>
            <g col w="fill" gap=8>
                <text s=11 w=700 color=0x777777>"MOTION · REORDER"</text>
                <text s=25 w=700 color=0x202124>"A list built for reordering."</text>
                <text s=13 color=0x666A73>"Click a row to move it down; each row springs to its new slot."</text>
            </g>
            <g col w="fill" h="fill" gap=8>
                <Row id={0} label="Baseline" number="01" accent=0x0070F3 order={order} />
                <Row id={1} label="Underline" number="02" accent=0x7928CA order={order} />
                <Row id={2} label="Strikethrough" number="03" accent=0xE5484D order={order} />
                <Row id={3} label="Highlight" number="04" accent=0xF5A623 order={order} />
                <Row id={4} label="Squiggle" number="05" accent=0x46A758 order={order} />
            </g>
        </g>
    }
}
