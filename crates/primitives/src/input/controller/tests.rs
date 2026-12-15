// Responsibility: Probes for focus ownership — identity is minted per control, so one copy of a widget cannot take another's focus.
//
// The controller has no other unit tests: everything else in it is a signal write or a delegation
// to a registry the sibling modules test directly. What is only testable here is the joining of the
// two — a registered stop, a focus move, and whether the *other* control noticed.

use super::super::control::ControlRef;
use super::super::focus::TabIndex;
use super::*;
use riode_core::dsl::ElementRef;
use riode_core::reactive::{ambient_guard, AmbientGuard, Cx, ReactiveRuntime};

/// A controller with no window behind it: real signals, no engine.
///
/// The guard is the caller's, and it is why the test binds it: a signal reads the runtime from the
/// thread's ambient stack, and a headless controller has no frame loop to push one. Dropping it
/// would make every later read panic rather than quietly read the wrong engine.
fn controller() -> (Rc<InputController>, AmbientGuard) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let input = cx.enter_keyed(CONTROLLER_KEY, || {
        Rc::new(InputController {
            order: Registry::default(),
            focused: use_signal::<Option<ControlKey>>(None),
            mode: use_signal(FocusMode::Pointer),
            revision: use_signal(0u64),
            reveal: RevealQueue::from_platform(),
            keymap: RefCell::new(Keymap::new()),
            dispatcher: KeyDispatcher::new(),
            scopes: RefCell::new(ScopeStack::new()),
            pending_autofocus: Cell::new(None),
            theme: use_signal(FocusTheme::default()),
            active: use_signal(true),
        })
    });
    (input, guard)
}

/// An unbound geometry handle: focus bookkeeping here never reads a rect.
fn unbound() -> ElementRef {
    ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
}

fn register(input: &InputController, control: ControlRef) {
    input.register(Entry {
        key: control.key(),
        index: TabIndex::Auto,
        node: unbound(),
        enabled: None,
        on_activate: None,
        order: None,
        scrollers: Vec::new(),
        scope: None,
    });
}

/// Two copies of one component, declared under the same name.
fn twins() -> (Rc<InputController>, ControlRef, ControlRef, AmbientGuard) {
    let (input, guard) = controller();
    let first = ControlRef::mint("save");
    let second = ControlRef::mint("save");
    register(&input, first);
    register(&input, second);
    (input, first, second, guard)
}

#[test]
fn two_controls_of_the_same_name_are_two_tab_stops() {
    let (input, first, second, _ambient) = twins();
    assert_eq!(input.len(), 2, "the shared label did not merge them");
    assert!(input.order.contains(first.key()) && input.order.contains(second.key()));
}

#[test]
fn focusing_one_copy_does_not_focus_the_other() {
    let (input, first, second, _ambient) = twins();
    assert!(first.focus(&input));
    assert!(first.is_focused(&input));
    assert!(!second.is_focused(&input), "the name is not the identity");
    assert_eq!(input.focused(), Some(first.key()));

    assert!(second.focus(&input));
    assert!(
        !first.is_focused(&input),
        "focus is one control's, not a name's"
    );
    assert!(second.is_focused(&input));
}

/// The bug the old by-name slot produced: unmounting one copy closed the slot both shared, so the
/// survivor's ring went down while it still owned focus.
#[test]
fn unmounting_one_copy_leaves_the_other_focused() {
    let (input, first, second, _ambient) = twins();
    assert!(first.focus(&input));
    input.unregister(second.key());

    assert_eq!(input.len(), 1, "the survivor is still registered");
    assert!(first.is_focused(&input), "its ring stayed up");
    assert!(
        !second.focus(&input),
        "the departed control is no longer reachable"
    );
    assert!(first.is_focused(&input), "and that was not a focus move");
}

/// A control that unmounts and comes back is a new instance: it inherits neither the tab slot nor the
/// place in the walk. Note what is deliberately *not* asserted — that unmounting blurs. An effect
/// teardown is indistinguishable from a rebuild in progress (unregister, rebuild, register), so
/// clearing focus on unregister would drop it on every rebuild of the focused control. The stale key
/// ages out instead: the slot is a tombstone, and Tab resolves from it like any other miss.
#[test]
fn a_returning_control_is_a_new_instance() {
    let (input, first, _, _ambient) = twins();
    assert!(first.focus(&input));
    input.unregister(first.key());
    let remounted = ControlRef::mint("save");
    register(&input, remounted);

    assert_ne!(remounted.key(), first.key());
    assert!(
        !input.order.contains(first.key()),
        "the slot is a tombstone"
    );
    assert!(!first.focus(&input), "and it is not a live stop");
    assert!(remounted.focus(&input), "the new instance is reachable");
}

/// Focus is published into the accessibility record from this router, and the join is the stop's
/// bound node: a control that is registered but not yet reconciled names no node, so nothing is
/// published. The failure this pins is the tempting `unwrap_or_default()`, which would announce the
/// zero node as focused while nothing on screen is.
#[test]
fn a_stop_without_a_reconciled_node_publishes_no_focus() {
    let (input, first, second, _ambient) = twins();
    assert!(first.focus(&input));

    assert_eq!(input.focused(), Some(first.key()));
    assert!(
        riode_core::a11y::published_focus().is_none(),
        "an unreconciled stop published a node the tree does not have"
    );

    assert!(second.focus(&input));
    assert!(
        riode_core::a11y::published_focus().is_none(),
        "the previous stop's node outlived the move"
    );
}
