// Responsibility: The shape picker — the floating card with its search field, categories and grid.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::icons::*;
use super::shapes::*;

/// The category rail, in the order the screenshot has it.
pub const CATEGORIES: [&str; 13] = [
    "Basic",
    "Geometry",
    "Objects",
    "Animals",
    "Nature",
    "Food",
    "Symbols",
    "Education",
    "Arts",
    "Science",
    "People",
    "Places",
    "Activities",
];

/// No row marked — the value a hover signal holds when the pointer is over none of them.
pub const NOTHING: usize = usize::MAX;

/// One category label, with the accent pill when it is the held one.
///
/// The card owns two signals — which category is chosen and which row is hovered — and a row reads
/// them where it paints. It owns no state of its own: a hook per row would be thirty-odd signals for
/// one hover, and a row that lives inside a card the board remounts would dispose its neighbours'.
#[component]
fn Category(
    label: &'static str,
    index: usize,
    chosen: Signal<usize>,
    hover: Signal<usize>,
) -> impl IntoElement {
    let held = move || chosen.get() == index;
    let wash = move || {
        Paint::Solid(if held() {
            ACCENT
        } else if hover.get() == index {
            shown()
        } else {
            Color::TRANSPARENT
        })
    };
    let ink = move || if held() { Color::white_alpha(1.0) } else { INK };
    let weight = move || if held() { 600u16 } else { 500u16 };
    let enter = move |_: &HoverInfo| {
        hover.set(index);
        Propagation::Bubble
    };
    let leave = move |_: &HoverInfo| {
        if hover.get() == index {
            hover.set(NOTHING);
        }
        Propagation::Bubble
    };
    view! {
        <row
            w="fill"
            h=23.0
            rounded=6.0
            fill=wash
            items="center"
            px=8.0
            cursor="pointer"
            on:pointer-enter=enter
            on:pointer-leave=leave
            on:click={move |_| chosen.set(index)}
        >
            <text fs=12.5 fw=weight color=ink>{label}</text>
        </row>
    }
}

/// The search field: a prompt and a magnifier. It does not filter yet — the card is a tester for the
/// board, and a search that silently filtered would hide half of what the grid can draw.
#[component]
fn Search() -> impl IntoElement {
    view! {
        <row w="fill" h=27.0 rounded=999.0 fill=Color::hex(0xF1F1F4) items="center" px=9.0 gap=6.0>
            <Glyph icon=Icon::Search size=12.0 tint=MUTED weight=1.8 />
            <text fs=12.5 fw=400 color=MUTED>{"Search"}</text>
        </row>
    }
}

/// One grid cell: the mark, and the click that places it.
#[component]
fn Cell(
    kind: ShapeKind,
    index: usize,
    hover: Signal<usize>,
    on_pick: Rc<dyn Fn(ShapeKind)>,
) -> impl IntoElement {
    let wash = move || {
        Paint::Solid(if hover.get() == index {
            Color::hex_alpha(0x0A84FF, 0.08)
        } else {
            Color::TRANSPARENT
        })
    };
    let enter = move |_: &HoverInfo| {
        hover.set(index);
        Propagation::Bubble
    };
    let leave = move |_: &HoverInfo| {
        if hover.get() == index {
            hover.set(NOTHING);
        }
        Propagation::Bubble
    };
    view! {
        <col
            w=96.0
            h=72.0
            rounded=8.0
            fill=wash
            place="center"
            cursor="pointer"
            label=kind.name()
            on:pointer-enter=enter
            on:pointer-leave=leave
            on:click={move |_| on_pick(kind)}
        >
            <ShapeMark kind=kind w=48.0 h=48.0 tint=SHAPE />
        </col>
    }
}

/// The card's right half: the catalogue in rows of three.
fn grid(hover: Signal<usize>, on_pick: Rc<dyn Fn(ShapeKind)>) -> Vec<Element> {
    ALL.chunks(3)
        .enumerate()
        .map(|(row_index, row)| {
            let cells = row
                .iter()
                .enumerate()
                .map(|(column, kind)| {
                    view! {
                        <Cell
                            kind=*kind
                            index={CATEGORIES.len() + row_index * 3 + column}
                            hover=hover
                            on-pick=on_pick.clone()
                        />
                    }
                    .into_element()
                })
                .collect::<Vec<_>>();
            view! {
                <row gap=0>{cells}</row>
            }
            .into_element()
        })
        .collect()
}

/// The whole card.
///
/// It floats over the window rather than in its flow: a picker is chrome *about* the board, and a
/// card in the flow would push the board down every time it opened.
///
/// The card owns no state, and that is a workaround with a name: the card is mounted inside a flow
/// node (`if picker.get()` on the board), and a flow node's subtree is re-evaluated when what it
/// reads changes — a re-evaluation the engine performs without re-creating the rows already painted.
/// A hook owned here is a handle the rows keep after its slot is disposed, so the board owns the two
/// indices the card reads and the card is a pure function of them. The day a flow node re-derives
/// its whole subtree, this moves back in.
#[component]
pub fn Picker(
    chosen: Signal<usize>,
    hover: Signal<usize>,
    on_pick: Rc<dyn Fn(ShapeKind)>,
    on_dismiss: Rc<dyn Fn()>,
) -> impl IntoElement {
    let categories = CATEGORIES
        .iter()
        .enumerate()
        .map(|(index, label)| {
            view! {
                <Category label=*label index=index chosen=chosen hover=hover />
            }
        })
        .collect::<Vec<_>>();
    view! {
        <col
            w=424.0
            rounded=14.0
            fill=Color::white_alpha(1.0)
            stroke=(1.0, hairline())
            shadow=float()
            clip
        >
            <row w="fill" h=46.0 items="center" px=12.0 gap=10.0>
                <Search />
                <IconButton
                    icon=Icon::Pen
                    size=26.0
                    tint=MUTED
                    on-press={on_dismiss.clone()}
                />
            </row>
            <row w="fill" h="fill" gap=0>
                <col w=140.0 py=6.0 px=8.0 gap=0 clip>{categories}</col>
                <g w=1.0 h="fill" fill=hairline() />
                <col w="fill" py=8.0 px=10.0 gap=0 clip>{grid(hover, on_pick)}</col>
            </row>
            <g h=10.0 />
        </col>
    }
}
