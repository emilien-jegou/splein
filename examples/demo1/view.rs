use riode::dsl::{GroupElement, IntoElement};
use riode::prelude::*;
use riode::paint::props::{blend, fill, opacity, rounded, squircle};
use riode::paint::{Fill, Paint};

pub const HOT_TITLE: &str = "Aurora — Demo 1";
pub const HOT_WIDTH: u32 = 500;
pub const HOT_HEIGHT: u32 = 482;
pub const HOT_BG: u32 = 0xFFFFFF;

#[component(name = "demo1::Page")]
pub fn Page() -> impl IntoElement {
    build_ui()
}

fn hello_text(active: Signal<bool>) -> impl IntoElement {
    // A run has no axes, so its colour is one live prop: `when` composes the two values into the
    // single binding the run re-reads.
    let color = Prop::Static(Color::WHITE).when(move || active.get(), Color::BLACK);
    view! {
                    <col
                        w=127.0
                        h=96.0
                        squircle=999.0
                        fill=0x0000FF
                        items="center"
                        justify="center"
                        role="button"
                        label="Say hello"
                    >
                        <text
                            selectable=true
                            fs=16.0
                            lh=20.0
                            text:color={color}
                        >"Hello you"</text>
                    </col>
    }
}

fn compile_only_probes() {
    let center = text::TextAlign::Center;
    // Compile-only RSX probes for prop parsing and typed-expression fallback;
    // none of these builders is mounted.
    if false {
        let _ = view! { <scroll axis="horizontal" /> };
        let _ = view! { <scroll axis="vertical" overscroll="12px" /> };
        let _ = view! {
            <col
                w="50%"
                aspect-ratio="16:9"
                my="4px"
                mx="8px"
                p="2px"
                z="3"
                items="stretch"
                justify="space-between"
                flow-wrap="wrap"
                anchor="center"
                hit-test="opaque"
                clip="false"
                gap="8px"
                visible="false"
                fill="#336699"
                blend="multiply"
                opacity="0.5"
                rounded="8px"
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
                selection-fill={[Fill::solid(Color::WHITE)]}
                fw="700"
                max-lines="2"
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
            // A conditional axis is still the tag's own declaration: `@hovered` is one of the five
            // `<g>` declares, and the arm below reads the very bit the override wrote.
            <g @hovered={true} if @hovered { col fill="#112233" } />
        };
    }
}

pub fn build_ui() -> GroupElement {
    let active = use_signal(false);
    let click_active = active;
    let toggled = move || active.get();

    compile_only_probes();

    view! {
        <col
            w="fill"
            h="fill"
            fill=0xFFFFFF
            items="center"
            justify="center"
        >
            <col
                w=500.0
                h="fill"
                my=41.0
                fill=0xCA6D60
                items="center"
                justify="center"
            >
                <col
                    w=460.0
                    h=204.0
                    fill=0x336133
                    gap=16.0
                    items="center"
                    justify="center"
                >
                    {hello_text(active)}
                    <g w=116.0 h=45.0 fill=0xFFFFFF>
                        <text
                            selectable=true
                            fs=12.0
                            lh=16.0
                            color=Color::BLACK
                            anchor=Anchor::BottomRight
                        >"bottom-right"</text>
                    </g>
                    <col
                        w=140.0
                        h=144.0
                        fill=0xFF00FF
                        items="center"
                        justify="center"
                    >
                        <text
                            fs=12.0
                            selectable=true
                            lh=16.0
                            color=Color::WHITE
                        >"with radius"</text>
                    </col>
                </col>
                <g
                    w=460.0
                    h=58.0
                    on:click={move |_| click_active.set(!click_active.get())}
                    rounded=12.0
                    // A prop carries its own reactivity: the signal is read where the value is
                    // resolved, so a click repaints without a rebuild.
                    fill={Prop::Static(Paint::solid(0x182A38)).when(toggled, 0x666666)}
                    opacity={Prop::Static(1.0f32).when(toggled, 0.5)}
                >
                    <text
                        fs=14.0
                        lh=18.0
                        color=Color::WHITE
                        anchor=Anchor::Center
                    >"Click to toggle nested conditional props"</text>
                </g>
            </col>
        </col>
    }
}

#[axes]
pub struct ForwardingProbeAxes {
    hovered: bool,
}

#[component]
fn ForwardingProbe(
    #[axe(group)] axes: ForwardingProbeAxes,
    tone: Color,
    alternate: Option<Color>,
    paint: riode::GroupMarkerProps,
) -> impl IntoElement {
    let _ = alternate;
    view! { <g @=axes fill={tone} {..paint} /> }
}

#[allow(dead_code)]
fn component_conditional_forwarding_compile_probe() {
    let _ = view! {
        <ForwardingProbe
            tone=Color::WHITE
            alternate=Color::BLACK
            @hovered={true}
            if @hovered {
                fill=Color::WHITE
            }
        />
    };
}

/// The conditional vocabulary in one tag: every arm below replaces a layout, paint or flow
/// property under a declared axis.
///
/// `@name` is only ever a name the tag declares, so a probe that needs two conditions declares two
/// axes. A value that is not a state — a count, a measurement — is not an axis: it composes into
/// the prop it drives (`Prop::when`), which is what `build_ui` does above.
#[axes]
pub struct VocabularyAxes {
    hovered: bool,
    pressed: bool,
}

#[component]
fn ConditionalVocabulary(#[axe(group)] axes: VocabularyAxes) -> impl IntoElement {
    view! {
        <col
            @=axes
            visible=true
            w=120.0
            h=40.0
            z=0
            opacity=1.0
            if @hovered {
                visible=false
                w=200.0
                h=60.0
                z=1
                opacity=0.5
            }
            if @hovered && @pressed {
                w=240.0
            }
            if @hovered == true || @pressed == false {
                h=80.0
            }
            if @pressed {
                fill="#112233"
                py="4px"
                px="8px"
            }
            if @hovered {
                m=5.0
                p=6.0
                items="center"
                justify="center"
                clip=true
                absolute=true
                anchor="center"
                aspect-ratio=1.5
                isolate-children=true
                is-overlay=true
                transform={Transform::from_translation(1.0, 2.0)}
                scroll-offset-x=2.0
                scroll-offset-y=4.0
                x=12.0
                y=8.0
            }
            if @pressed {
                mx=8
                py=4
                justify="end"
                items="start"
                gap=10
                gap-x=3
                gap-y=2
            }
        />
    }
}
