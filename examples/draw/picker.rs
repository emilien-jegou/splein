// Responsibility: The shape picker — the card of marks that creates one on the board.

use std::rc::Rc;

use riode::paint::props::{fill, rounded, shadow, stroke};
use riode::prelude::*;

use super::chrome::*;
use super::shapes::*;

/// One grid cell: the mark, and the click that places it.
///
/// The card owns two signals — which cell is hovered, and which category is chosen — and a cell reads
/// them where it paints. It owns no state of its own: a hook per cell would be a handle its own paint
/// closure can outlive, and the drain then reads a disposed slot.
#[component]
fn Cell(
    kind: ShapeKind,
    index: usize,
    hover: Signal<usize>,
    on_pick: Rc<dyn Fn(ShapeKind)>,
) -> impl IntoElement {
    let wash = move || {
        Paint::Solid(if hover.get() == index {
            shown()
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
            hover.set(NO_ROW);
        }
        Propagation::Bubble
    };
    view! {
        <col
            key=format!("cell-{index}")
            w=76.0
            h=64.0
            rounded=8.0
            fill=wash
            place="center"
            cursor="pointer"
            role="button"
            label={kind.name()}
            on:pointer-enter=enter
            on:pointer-leave=leave
            // A pick is fire-and-forget — the cell holds no gesture and is about to be gone — so
            // the default fires it at the press. Hover handlers do not change that: a hover is not a
            // way to take a press back.
            on:click={move |_| on_pick(kind)}
        >
            <ShapeMark kind=kind w=40.0 h=40.0 tint=SHAPE />
        </col>
    }
}

/// The card: the catalogue in rows of three, and nothing else.
///
/// It floats over the board rather than in its flow — a picker is chrome *about* the board, and a card
/// in the flow would push the board's content aside every time it opened. Its own state is the hover
/// index, which is a *group* signal: see [`Cell`].
#[component]
pub fn Picker(hover: Signal<usize>, on_pick: Rc<dyn Fn(ShapeKind)>) -> impl IntoElement {
    let cells = ALL
        .chunks(3)
        .enumerate()
        .map(|(row, kinds)| {
            let row_cells = kinds
                .iter()
                .enumerate()
                .map(|(column, kind)| {
                    view! {
                        <Cell
                            kind=*kind
                            index={row * 3 + column}
                            hover=hover
                            on-pick=on_pick.clone()
                        />
                    }
                    .into_element()
                })
                .collect::<Vec<_>>();
            view! {
                <row gap=2>{row_cells}</row>
            }
            .into_element()
        })
        .collect::<Vec<_>>();
    view! {
        <col
            key="picker"
            rounded=14.0
            p=8.0
            gap=2
            fill=Color::white_alpha(1.0)
            stroke=(1.0, hairline())
            shadow=float()
            clip
        >
            {cells}
        </col>
    }
}
