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

/// One category label, with the accent pill when it is the held one.
#[component]
fn Category(label: &'static str, index: usize, chosen: Signal<usize>) -> impl IntoElement {
    let hover = use_signal(false);
    let wash = hover.map(move |over| match (chosen.get() == index, over) {
        (true, _) => ACCENT,
        (false, true) => Color::hex_alpha(0x000000, 0.04),
        (false, false) => Color::TRANSPARENT,
    });
    let ink = chosen.map(move |now| if now == index { Color::white_alpha(1.0) } else { INK });
    let weight = chosen.map(move |now| if now == index { 600u16 } else { 500u16 });
    view! {
        <row
            w="fill"
            h=23.0
            rounded=6.0
            fill=wash
            items="center"
            px=8.0
            cursor="pointer"
            on:pointer-enter={move |_| hover.set(true)}
            on:pointer-leave={move |_| hover.set(false)}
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
fn Cell(kind: ShapeKind, on_pick: Rc<dyn Fn(ShapeKind)>) -> impl IntoElement {
    let hover = use_signal(false);
    let wash = hover.map(move |over| {
        if over {
            Color::hex_alpha(0x0A84FF, 0.07)
        } else {
            Color::TRANSPARENT
        }
    });
    view! {
        <col
            w=96.0
            h=66.0
            rounded=8.0
            fill=wash
            place="center"
            cursor="pointer"
            label=kind.name()
            on:pointer-enter={move |_| hover.set(true)}
            on:pointer-leave={move |_| hover.set(false)}
            on:click={move |_| on_pick(kind)}
        >
            <ShapeMark kind=kind w=44.0 h=44.0 tint=SHAPE />
        </col>
    }
}

/// The card's right half: the catalogue in rows of three.
fn grid(on_pick: Rc<dyn Fn(ShapeKind)>) -> Vec<Element> {
    ALL.chunks(3)
        .map(|row| {
            let cells = row
                .iter()
                .map(|kind| {
                    let on_pick = on_pick.clone();
                    view! {
                        <Cell kind=*kind on-pick=on_pick />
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
#[component]
pub fn Picker(
    chosen: Signal<usize>,
    on_pick: Rc<dyn Fn(ShapeKind)>,
    on_dismiss: Rc<dyn Fn()>,
) -> impl IntoElement {
    // The body is an `Fn`, so a prop is cloned where it is used rather than moved: a handler that
    // captured the prop itself would make the component single-shot.
    let pick = on_pick.clone();
    let dismiss = on_dismiss.clone();
    let categories = CATEGORIES
        .iter()
        .enumerate()
        .map(|(index, label)| {
            view! {
                <Category label=*label index=index chosen=chosen />
            }
        })
        .collect::<Vec<_>>();
    view! {
        <row
            absolute
            left=0.0
            top=56.0
            w="fill"
            place="center"
            hit-test="passthrough"
            z=40
        >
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
                        on-press={Rc::new(move || dismiss()) as Rc<dyn Fn()>}
                    />
                </row>
                <row w="fill" h="fill" gap=0>
                    <col w=140.0 py=6.0 px=8.0 gap=0 clip>{categories}</col>
                    <g w=1.0 h="fill" fill=hairline() />
                    <col w="fill" py=8.0 px=10.0 gap=0 clip>
                        {grid(pick)}
                    </col>
                </row>
                <g h=10.0 />
            </col>
        </row>
    }
}
