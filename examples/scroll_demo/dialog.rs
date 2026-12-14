// Responsibility: Scroll-demo dialog row — a trapped, restoring, autofocusing scope that owns Tab and Escape while it is open.

use super::chrome::*;
use riode::prelude::*;
use riode::riode_primitives::input::{FocusScopeProps, FocusableProps, InputController, TabIndex};
use std::rc::Rc;

/// This demo's scope id. Any `u32` that no other scope uses.
const DIALOG: u32 = 7;

/// One chip inside the dialog. Its `scope` is what puts it under the trap.
#[component]
fn DialogChip(
    input: Rc<InputController>,
    name: &'static str,
    label: &'static str,
    hits: Signal<u32>,
) -> impl IntoElement {
    let on_activate = {
        Rc::new(move || hits.set(hits.get() + 1)) as Rc<dyn Fn()>
    };
    view! {
        <Focusable
            input=input
            name=name
            scope=DIALOG
            on-activate=on_activate
        >
            <row w=120 h=40 fill=SURFACE place="center">
                <text fs=13 color=INK>{label}</text>
            </row>
        </Focusable>
    }
}

/// The open dialog: a trap, so Tab cycles these two stops and nothing behind them.
#[component]
fn DialogBody(input: Rc<InputController>, hits: Signal<u32>, close: Rc<dyn Fn()>) -> impl IntoElement {
    let dismiss = Rc::clone(&close);
    view! {
        <FocusScope
            input={input.clone()}
            scope=DIALOG
            trap=true
            restore=true
            autofocus=true
            opaque=true
            on-dismiss=dismiss
        >
            <row w="fill" gap=10 items="center" fill=SURFACE p=10>
                <DialogChip input={input.clone()} name="dialog-a" label="Inside A" hits={hits.clone()} />
                <DialogChip input={input.clone()} name="dialog-b" label="Inside B" hits={hits.clone()} />
                <text fs=12 color=BODY>
                    {"Tab stays here · Escape closes · focus returns to the opener"}
                </text>
            </row>
        </FocusScope>
    }
}

#[component]
fn DialogClosed(open: Signal<bool>) -> impl IntoElement {
    view! {
        <g on:pointer-down={move |_: &PointerEvent| open.set(true)}>
            <text fs=12 color=MUTED>
                {"closed — Enter on the opener, or click this line, to open a trapped scope"}
            </text>
        </g>
    }
}

#[component]
fn DialogSlot(
    input: Rc<InputController>,
    open: Signal<bool>,
    hits: Signal<u32>,
) -> impl IntoElement {
    view! {
        <col>
            // A branch between children is a flow node: it re-evaluates when `open` changes. An
            // `if` in the body would choose its arm once, at mount, and never swap.
            if open.get() {
                <DialogBody
                    input={input.clone()}
                    hits={hits.clone()}
                    close={Rc::new(move || open.set(false)) as Rc<dyn Fn()>}
                />
            } else {
                <DialogClosed open={open} />
            }
        </col>
    }
}

/// Opens a modal-ish scope: Tab is trapped inside it, Escape dismisses it, and focus comes back to
/// the opener — the three behaviours a dialog needs, all from the scope stack.
#[component]
pub fn DialogRow(input: Rc<InputController>) -> impl IntoElement {
    let open = use_signal(false);
    let hits = use_signal(0u32);
    let on_activate = { Rc::new(move || open.set(true)) as Rc<dyn Fn()> };
    view! {
        <row w="fill" h=132 place="center" gap=16>
            <row w=96 h="fill" place="center">
                <Eyebrow label="SCOPE" />
            </row>
            <col w="fill" h="fill" p=14 gap=8 fill=SURFACE>
                <row gap=12 items="center">
                    <Focusable
                        input={input.clone()}
                        name="dialog-open"
                        tab-index=TabIndex::Auto
                        on-activate=on_activate
                    >
                        <row w=132 h=44 fill=SURFACE place="center">
                            <text fs=13 color=INK>{"Open scope"}</text>
                        </row>
                    </Focusable>
                    <text fs=12 color=INK>{hits.map(|n| format!("activations: {n}"))}</text>
                </row>
                <DialogSlot input=input open=open hits=hits />
            </col>
        </row>
    }
}
