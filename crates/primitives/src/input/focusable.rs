// Responsibility: The Focusable wrapper — binds a control's geometry, registers it as a tab stop, and routes press and activation to the controller.

use super::control::{use_control, ControlRef};
use super::controller::InputController;
use super::focus::{Entry, FocusMode, TabIndex};
use super::keymap::ScopeId;
use super::ring::ring_material;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::{Element, IntoElement};
use riode_core::input::event::PointerEvent;
use riode_core::reactive::hooks::use_effect;
use riode_core::reactive::prop::Prop;
use riode_macros::component;
use riode_primitives_macros::view;
use std::rc::Rc;

/// Wraps content as one keyboard-reachable control.
///
/// The wrapper owns everything a tab stop needs and nothing the engine owns: an `ElementRef` for
/// its geometry (bound by `bind_ref`), its position in the walk, and what Enter/Space mean. Focus
/// itself lives in the [`InputController`], which the app creates once at the root with
/// [`use_input`](super::use_input) and passes here — the same explicit threading `ScrollHandle`
/// uses, because a component body cannot read a context eagerly.
///
/// Keys are not handled here: the controller's root handler owns Tab/Shift+Tab/Enter/Space, and
/// every other key bubbles past this wrapper untouched.
///
/// Identity is minted, not named: two `Focusable`s declared `name="save"` are two tab stops, so a
/// reusable component never has to invent a unique string. A caller that wants to move focus itself
/// keeps the handle it declared — `let save = use_control("save")` — and passes it here.
#[component]
#[allow(clippy::too_many_arguments)] // Generated prop constructor: one parameter per attribute, named by the DSL.
pub fn Focusable(
    input: Rc<InputController>,
    // A diagnostic label: it reads in a log line or a test, and nothing compares it. Identity is
    // the `control` handle below, minted once per instance.
    name: &'static str,
    // The handle the caller holds, if it wants to move focus or read it. Omitted = this wrapper
    // mints its own, which still gives the control an identity of its own.
    control: Option<ControlRef>,
    #[prop(default = TabIndex::Auto)] tab_index: TabIndex,
    // What Enter and Space do while this control owns focus (omitted = nothing).
    on_activate: Option<Rc<dyn Fn()>>,
    // Scroll views wrapping this control, nearest first: Tab reveals the stop through them.
    #[prop(default = Vec::new())] scrollers: Vec<super::super::scroll::ScrollHandle>,
    // The control's corner radius, so the ring follows a rounded box instead of squaring it off.
    #[prop(default = 0.0)] ring_radius: f32,
    // The focus scope this control belongs to, if any. Declared rather than inherited, because a
    // riode component builds before its parent, so there is no ambient scope to inherit.
    scope: Option<ScopeId>,
    // Whether the control can take focus right now. Omitted = always. A disabled control keeps
    // its slot in the order (`Registry` tombstones it) so re-enabling does not move it.
    enabled: Option<Rc<dyn Fn() -> bool>>,
    // Explicit position within the `Auto` tier, for a container whose mount order is not its
    // visual order (an absolutely positioned toolbar, a reordered list). Omitted = mount order.
    order: Option<i32>,
    children: Vec<Element>,
) -> impl IntoElement {
    let node = use_ref();
    // Minted unconditionally: a hook that ran only when the caller passed no handle would shift
    // every later hook's ordinal slot. A supplied handle simply outranks the mint.
    let minted = use_control(name);
    let control = control.unwrap_or(minted);
    let key = control.key();
    // Registration pairs with teardown, so a rebuild unregisters then re-registers into the same
    // slot: `Registry` keeps tombstones for exactly this, and mount order survives.
    {
        let input = Rc::clone(&input);
        let entry = Entry {
            key,
            index: tab_index,
            node: node.clone(),
            enabled,
            on_activate,
            order,
            scrollers,
            scope,
        };
        use_effect(move || {
            input.register(entry.clone());
            let input = Rc::clone(&input);
            let unregister_key = entry.key;
            move || input.unregister(unregister_key)
        });
    }
    let press_input = Rc::clone(&input);
    let press_scope = scope;
    let ring_input = Rc::clone(&input);
    view! {
        <g
            bind-ref=node
            cursor="pointer"
            on:pointer-down={move |_: &PointerEvent| {
                // A press says how the user is driving even when it is not this control's to take.
                press_input.set_mode(Some(FocusMode::Pointer));
                // An opaque scope above this control owns the press: the page must not react to a
                // click that landed behind an overlay it already treats as opaque.
                if !press_input.press_blocked_from(press_scope) {
                    press_input.focus(key);
                }
            }}
        >{children}</g>
    }
    .after_children(Prop::dynamic(move || {
        ring_material()
            .theme(&ring_input.theme())
            .focused(ring_input.is_focused(key))
            .mode(ring_input.mode())
            .window_active(ring_input.window_active())
            .radius(ring_radius)
            .call()
    }))
}
