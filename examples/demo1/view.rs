use riode::dsl::{GroupElement, IntoElement};
use riode::prelude::*;
use riode_primitives::primitives::fill::Fill;
use riode_primitives::props::{blend, fill, opacity, rounded, squircle};

pub const HOT_TITLE: &str = "Aurora — Demo 1";
pub const HOT_WIDTH: u32 = 500;
pub const HOT_HEIGHT: u32 = 482;
pub const HOT_BG: u32 = 0xFFFFFF;

#[component(name = "demo1::Page")]
pub fn Page() -> impl IntoElement {
    build_ui()
}

fn hello_text(active: Signal<bool>) -> impl IntoElement {
    view! {
                    <g
                        col
                        w={127.0}
                        h={96.0}
                        squircle=999.0
                        fill=0x0000FF
                        align_v="center"
                        align_h="center"
                    >
                        <text
                            @active={active.clone()}
                            selectable={true}
                            s={16.0}
                            lh={20.0}
                            text_color=Color::WHITE
                            if @active {
                                text_color=Color::BLACK
                            }
                        >"Hello you"</text>
                    </g>
    }
}

fn compile_only_probes(active: Signal<bool>) {
    let center = text::TextAlign::Center;
    // Compile-only RSX probes for prop parsing and typed-expression fallback;
    // none of these builders is mounted.
    if false {
        let _ = view! { <g scroll="horizontal" /> };
        let _ = view! {
            <g
                w="50%"
                aspect_ratio="16:9"
                my="4px"
                mx="8px"
                p="2px"
                z="3"
                col
                align_v="stretch"
                align_h="space-between"
                flow_wrap="wrap"
                anchor="center"
                hit_test="opaque"
                clip="false"
                gap="8px"
                overscroll="12px"
                visible="false"
                fill="#336699"
                blend="multiply"
                opacity="0.5"
                rounded="8px"
                surface={[Fill::solid(Color::WHITE)]}
                after_children={[Fill::solid(Color::WHITE)]}
                composite={Chain::empty()}
            />
        };
        let _ = view! {
            <text
                align="center"
                wrap="balance"
                overflow="ellipsis"
                decoration="underline | overline"
                lh="120%"
                color="#336699"
                selection_fill={[Fill::solid(Color::WHITE)]}
                weight="700"
                max_lines="2"
            >"compile probe"</text>
        };
        let _ = view! { <text align=center>"typed expression"</text> };
        let _ = view! {
            <img
                fit="contain"
                w="50%"
                h="120px"
            />
        };
        let _ = view! {
            <g
                @active={active.clone()}
                if @active {
                    col
                    fill="#112233"
                }
            />
        };
    }
}

pub fn build_ui() -> GroupElement {
    let active = use_signal(false);
    let click_active = active;

    compile_only_probes(active);

    view! {
        <g
            col
            w="fill"
            h="fill"
            fill=0xFFFFFF
            align_v="center"
            align_h="center"
        >
            <g
                col
                w={500.0}
                h="fill"
                my={41.0}
                fill=0xCA6D60
                align_v="center"
                align_h="center"
            >
                <g
                    col
                    w={460.0}
                    h={204.0}
                    fill=0x336133
                    gap={16.0}
                    align_v="center"
                    align_h="center"
                >
                    {hello_text(active)}
                    <g w={116.0} h={45.0} fill=0xFFFFFF>
                        <text
                            selectable={true}
                            s={12.0}
                            lh={16.0}
                            color={Color::BLACK}
                            anchor={Anchor::BottomRight}
                        >"bottom-right"</text>
                    </g>
                    <g
                        col
                        w={140.0}
                        h={144.0}
                        fill=0xFF00FF
                        align_v="center"
                        align_h="center"
                    >
                        <text
                            s={12.0}
                            selectable={true}
                            lh={16.0}
                            color={Color::WHITE}
                        >"with radius"</text>
                    </g>
                </g>
                <g
                    w={460.0}
                    h={58.0}
                    on_click={move |_| click_active.set(!click_active.get())}
                    @active={active.clone()}
                    rounded=12.0
                    fill=0x182A38
                    opacity=1.0
                    if @active {
                        fill=0x0055FF
                        opacity=0.5
                        squircle=22.0
                        if @active {
                            fill=0x666666
                        }
                    }
                >
                    <text
                        s={14.0}
                        lh={18.0}
                        color={Color::WHITE}
                        anchor={Anchor::Center}
                    >"Click to toggle nested conditional props"</text>
                </g>
            </g>
        </g>
    }
}

#[component(paint(fill))]
fn ForwardingProbe(tone: Color, alternate: Option<Color>, paint: riode::GroupMarkerProps) -> impl IntoElement {
    let _ = alternate;
    view! { <g fill={tone} {..paint} /> }
}

#[allow(dead_code)]
fn component_conditional_forwarding_compile_probe() {
    let active = use_signal(false);
    let _ = view! {
        <ForwardingProbe
            tone={Color::WHITE}
            alternate={Color::BLACK}
            @active={active.clone()}
            if @active {
                fill={Color::WHITE}
            }
        />
    };
}

#[allow(dead_code)]
fn conditional_visibility_compile_probe() {
    let active = use_signal(false);
    let enabled = use_signal(true);
    let level = use_signal(3_i32);
    let _ = view! {
        <g
            @active={active.clone()}
            @enabled={enabled}
            @level={level}
            visible=true
            w={120.0}
            h={40.0}
            z={0}
            opacity=1.0
            if @active {
                visible=false
                w={200.0}
                h={60.0}
                z={1}
                opacity=0.5
            }
            if @active && @enabled {
                w={240.0}
            }
            if @active == true || @enabled == false {
                h={80.0}
            }
            if @level != 0 { w={250.0} }
            if @level < 4 { h={70.0} }
            if @level <= 3 { z={2} }
            if @level > 2 { z={3} }
            if @level >= 3 { opacity=0.75 }
            if @level == 3 { x={12.0} }
            if @level != 0 { y={8.0} }
            if @level > 2 { transform={Transform::from_translation(1.0, 2.0)} }
            if @level == 3 { scroll_offset_x={2.0} }
            if @level != 0 { scroll_offset_y={4.0} }
            if @level == 999 {
                fill="#112233"
                row
                py="4px"
                px="8px"
            }
            if @level == 3 {
                m={5.0}
                p={6.0}
                align_v="center"
                align_h="center"
                clip=true
                absolute=true
                anchor="center"
                aspect_ratio=1.5
                scrollable=true
                overscroll=8.0
                isolate_children=true
                is_overlay=true
                scroll="vertical"
                col
            }
            if @level > 1 {
                mx=8
                py=4
                align_h="end"
                align_v="start"
                gap=10
                gap_x=3
                gap_y=2
            }
        />
    };
}
