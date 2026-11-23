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

pub fn build_ui() -> GroupElement {
    let active = use_signal(false);
    let click_active = active.clone();
    let center = riode::text::TextAlign::Center;

    // Compile-only RSX probes for prop parsing and typed-expression fallback;
    // none of these builders is mounted.
    if false {
        use riode::dsl::CoreElement;

        let _ = view! { <g scroll="horizontal" /> };
        let _ = view! {
            <g
                width="50%"
                aspect_ratio="16:9"
                margin="4px 8px"
                padding="2px"
                z="3"
                direction="column"
                alignment="stretch"
                distribution="space-between"
                flow_wrap="wrap"
                anchor="center"
                hit_test="opaque"
                clip="false"
                gap="8px"
                overscroll="12px"
                layout_presence="placeholder"
                fill="#336699"
                blend="multiply"
                opacity="0.5"
                rounded="8px"
                material={[Fill::solid(Color::WHITE)]}
                overlay={[Fill::solid(Color::WHITE)]}
                effect={[]}
            />
        };
        let _ = view! {
            <text
                align="center"
                wrap="balance"
                overflow="ellipsis"
                decoration="underline | overline"
                line_height="120%"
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
                width="50%"
                height="120px"
                margin="4px 8px"
            />
        };
        let _ = view! {
            <g
                @active={active.clone()}
                if @active {
                    direction="column"
                    fill="#112233"
                }
            />
        };
    }

    view! {
        <g
            col
            width="fill"
            height="fill"
            fill=0xFFFFFF
            alignment="center"
            distribution="center"
        >
            <g
                col
                width={500.0}
                height="fill"
                margin={Margin::y(41.0)}
                fill=0xCA6D60
                alignment="center"
                distribution="center"
            >
                <g
                    col
                    width={460.0}
                    height={204.0}
                    fill=0x336133
                    gap={16.0}
                    alignment="center"
                    distribution="center"
                >
                    <g
                        col
                        width={127.0}
                        height={96.0}
                        squircle=999.0
                        fill=0x0000FF
                        alignment="center"
                        distribution="center"
                    >
                        <text
                            @active={active.clone()}
                            selectable={true}
                            size={16.0}
                            line_height={20.0}
                            text_color=Color::WHITE
                            if @active {
                                text_color=Color::BLACK
                            }
                        >"Hello you"</text>
                    </g>
                    <g width={116.0} height={45.0} fill=0xFFFFFF>
                        <text
                            selectable={true}
                            size={12.0}
                            line_height={16.0}
                            color={Color::BLACK}
                            anchor={Anchor::BottomRight}
                        >"bottom-right"</text>
                    </g>
                    <g
                        col
                        width={140.0}
                        height={144.0}
                        fill=0xFF00FF
                        alignment="center"
                        distribution="center"
                    >
                        <text
                            size={12.0}
                            selectable={true}
                            line_height={16.0}
                            color={Color::WHITE}
                        >"with radius"</text>
                    </g>
                </g>
                <g
                    width={460.0}
                    height={58.0}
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
                        size={14.0}
                        line_height={18.0}
                        color={Color::WHITE}
                        anchor={Anchor::Center}
                    >"Click to toggle nested conditional props"</text>
                </g>
            </g>
        </g>
    }
}

#[component]
fn ForwardingProbe(tone: Color, alternate: Option<Color>) -> impl IntoElement {
    let _ = alternate;
    view! { <g fill={tone} /> }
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
                alternate={Color::WHITE}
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
            width={120.0}
            height={40.0}
            z={0}
            opacity=1.0
            if @active {
                visible=false
                width={200.0}
                height={60.0}
                z={1}
                opacity=0.5
            }
            if @active && @enabled {
                width={240.0}
            }
            if @active == true || @enabled == false {
                height={80.0}
            }
            if @level != 0 { width={250.0} }
            if @level < 4 { height={70.0} }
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
                direction="row"
                padding="4px 8px"
            }
            if @level == 3 {
                margin={Margin::all(5.0)}
                padding={Padding::all(6.0)}
                alignment="center"
                distribution="center"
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
