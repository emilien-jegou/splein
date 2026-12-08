// Responsibility: The portal showcase — a tooltip, a menu, a toast and a modal, each landing on a shell anchor.

#[path = "../common/motion_ui.rs"]
mod motion_ui;

use riode::prelude::*;
use riode_primitives::props::{fill, rounded};

use motion_ui::*;

/// Window chrome shared by the release driver (`main.rs`) and the hot entry.
pub const HOT_TITLE: &str = "Aurora — Web 03 · Portal";
pub const HOT_WIDTH: u32 = 900;
pub const HOT_HEIGHT: u32 = 720;
pub const HOT_BG: u32 = PAGE;

/// Destructive-action red, local to this demo: the shared palette has no
/// danger tone, and a portal showcase needs one thing to be irreversible.
const DANGER: u32 = 0xB3261E;

/// The toast channel: declared once at module scope, provided once by the
/// shell, consumed anywhere under it. The call site is the identity.
static TOASTS: Context<PortalRef> = initContext!();

/// The page.
///
/// Four anchors, all siblings of the content so nothing above can clip them:
/// the tooltip layer, the menu layer, the modal scrim and the toast stack.
/// Their position is the only thing the shell decides; what lands in them is
/// written by the feature that owns the content.
#[component(name = "portal_demo::Page")]
pub fn Page() -> impl IntoElement {
    let tip = use_portal();
    let menu = use_portal();
    let modal = use_portal();
    let toasts = use_portal();
    let channel = use_signal(toasts.clone());

    view! {
        <Provider grant={TOASTS.provide(channel)}>
            <col w="fill" h="fill" fill=PAGE p=24 gap=16>
                <text fs=20 fw=700 color=INK>"Content that lives somewhere else."</text>
                <text fs=13 color=BODY>
                    "Each card owns its state. The thing it shows is declared in the card and lands on a \
                     shell anchor, so no clip between them can cut it."
                </text>
                <row w="fill" gap=16>
                    <TooltipCard tip={tip.clone()} />
                    <MenuCard menu={menu.clone()} />
                </row>
                <DangerCard modal={modal.clone()} toasts={TOASTS.get()} />

                // The anchors. Empty, absolutely placed, and outside every
                // card's clip: this is the whole reason the layers escape.
                <g absolute x=260.0 y=196.0 ref=tip />
                <g absolute x=620.0 y=196.0 ref=menu />
                <g absolute w="fill" h="fill" ref=modal />
                <col absolute x=24.0 y=560.0 gap=8 ref=toasts />
            </col>
        </Provider>
    }
}

/// A tooltip that escapes a clipping row.
///
/// The row below clips, so anything drawn inside it is cut at 36 px. The tip
/// is declared inside the trigger and rendered by the anchor instead: it sizes
/// to its own text and paints above the clip.
#[component]
fn TooltipCard(tip: PortalRef) -> impl IntoElement {
    view! {
        <col w=400.0 gap=8 p=16 fill=SURFACE rounded=12>
            <Eyebrow label="1 — TOOLTIP" />
            <text fs=14 color=INK>"A trigger inside a clipped row"</text>
            <g w="fill" h=36 clip>
                <TipTrigger tip=tip />
            </g>
            <text fs=12 color=MUTED>"The tip below is the anchor's child, not the row's."</text>
        </col>
    }
}

#[component]
fn TipTrigger(tip: PortalRef) -> impl IntoElement {
    let hovered = use_signal(false);
    view! {
        <row
            w=180.0
            h=32.0
            place="center"
            fill=CHIP
            rounded=6
            on_pointer_enter={move |_: &HoverInfo| hovered.set(true)}
            on_pointer_leave={move |_: &HoverInfo| hovered.set(false)}
        >
            <text fs=12 color="#FFFFFF">"hover me"</text>
            <if hovered.get()>
                <portal on={tip.clone()}>
                    <col w=210.0 h=34.0 place="center" fill=ACCENT rounded=6>
                        <text fs=12 color="#FFFFFF">"declared here, painted there"</text>
                    </col>
                </portal>
            </if>
        </row>
    }
}

/// A select whose menu is not clipped by the field.
#[component]
fn MenuCard(menu: PortalRef) -> impl IntoElement {
    let open = use_signal(false);
    let value = use_signal(String::from("Choose one"));

    view! {
        <col w=400.0 gap=8 p=16 fill=SURFACE rounded=12>
            <Eyebrow label="2 — MENU" />
            <text fs=14 color=INK>"A field that does not resize"</text>
            <row
                w=200.0
                h=36.0
                p=10
                place="center"
                fill=PAGE
                rounded=6
                on_click={move |_| open.set(!open.get())}
            >
                <text fs=13 color=INK>"{value}"</text>
            </row>
            <if open.get()>
                <portal on={menu.clone()}>
                    <col w=200.0 gap=2>
                        <MenuItem label="First option" value=value open=open />
                        <MenuItem label="Second option" value=value open=open />
                        <MenuItem label="Third option" value=value open=open />
                    </col>
                </portal>
            </if>
        </col>
    }
}

#[component]
fn MenuItem(label: &'static str, value: Signal<String>, open: Signal<bool>) -> impl IntoElement {
    view! {
        <row
            w="fill"
            h=32.0
            p=10
            place="center"
            fill=SURFACE
            rounded=6
            on_click={move |_| {
                value.set(label.to_string());
                open.set(false);
            }}
        >
            <text fs=13 color=INK>{label}</text>
        </row>
    }
}

/// A feature that raises a toast and a modal without threading anything.
///
/// `toasts` arrives as a *marker*, not a value, and it is resolved inside the click handler rather
/// than in the body. A body has no node, so a context read there does not fail loudly at build — the
/// panic boundary turns the whole card into a placeholder — while a handler runs with the node it was
/// dispatched to entered, which is exactly where the nearest provider is reachable.
#[component]
fn DangerCard(modal: PortalRef, toasts: Prop<PortalRef>) -> impl IntoElement {
    let confirming = use_signal(false);

    view! {
        <col w="fill" gap=12 p=16 fill=SURFACE rounded=12>
            <Eyebrow label="3 — TOASTS AND A MODAL" />
            <text fs=14 color=INK>"Nothing between here and the shell knows."</text>
            <row gap=12>
                <row
                    w=200.0
                    h=36.0
                    place="center"
                    fill=DANGER
                    rounded=6
                    on_click={move |_| {
                        toasts.clone().evaluate().mount(view! {
                            <row w=360.0 h=44.0 p=12 place="center" fill=CHIP rounded=8>
                                <text fs=13 color="#FFFFFF">"Account deleted"</text>
                            </row>
                        });
                    }}
                >
                    <text fs=13 color="#FFFFFF">"raise a toast"</text>
                </row>
                <row
                    w=200.0
                    h=36.0
                    place="center"
                    fill=ACCENT
                    rounded=6
                    on_click={move |_| confirming.set(true)}
                >
                    <text fs=13 color="#FFFFFF">"open a modal"</text>
                </row>
            </row>
            <if confirming.get()>
                <portal on={modal.clone()}>
                    <g w="fill" h="fill" fill={Color::rgba(0.04, 0.04, 0.05, 0.45)} hit_test="opaque" on_click={move |_| confirming.set(false)}>
                        <col
                            absolute
                            x=280.0
                            y=260.0
                            w=340.0
                            h=160.0
                            p=20
                            gap=12
                            place="center"
                            fill=SURFACE
                            rounded=12
                            hit_test="opaque"
                        >
                            <text fs=16 fw=700 color=INK>"Really delete it?"</text>
                            <text fs=12 color=MUTED>"This modal lives above the whole page."</text>
                            <row
                                w=140.0
                                h=34.0
                                place="center"
                                fill=DANGER
                                rounded=6
                                on_click={move |_| confirming.set(false)}
                            >
                                <text fs=13 color="#FFFFFF">"close"</text>
                            </row>
                        </col>
                    </g>
                </portal>
            </if>
        </col>
    }
}
