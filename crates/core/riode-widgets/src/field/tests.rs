// Responsibility: Def-level proof of the field's wiring — pass-throughs, placeholder, single_line, and the on_input relay.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::{declares, HasAxes};
use riode_core::foundation::{Chain, Color, Solid, Sizing};
use riode_core::reactive::{ambient_guard, ReactiveRuntime, Signal};
use riode_elements::text::{LineHeight, TextInput};

use super::{editable_run, placeholder_run, relay, FieldSpec};

/// A spec with every pass-through prop set, so the run shows each one.
fn full_spec(single_line: bool) -> FieldSpec {
    FieldSpec {
        initial: "seed".to_string(),
        placeholder: Some("Type here".to_string()),
        on_input: None,
        single_line,
        s: Some(14.0),
        lh: Some(LineHeight::Multiple(1.4)),
        weight: Some(600),
        color: Some(Color::hex(0xE4E4E7)),
        caret_fill: Some(Chain::from(Solid::new(Color::hex(0xFF00FF)))),
        selection_fill: Some(Chain::from(Solid::new(Color::hex(0x00FF00)))),
        max_chars: Some(64),
        w: Some(Sizing::from(280.0)),
        h: Some(Sizing::from(36.0)),
        fill: None,
        p: Some(10.0),
        rounded: Some(8.0),
    }
}

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn pass_through_props_land_on_the_run() {
    let spec = full_spec(true);
    let relayed = TextInput(Rc::new(|_: &riode_core::input::InputInfo| {}));
    let run = editable_run(&spec, &relayed);
    assert_eq!(run.content.evaluate(), "seed");
    assert!(run.editable, "the field's run is the editable one");
    assert!(run.single_line, "Input pins `single_line` on");
    assert_eq!(run.size, 14.0);
    assert_eq!(run.line_height, LineHeight::Multiple(1.4));
    assert_eq!(run.weight, 600);
    assert_eq!(run.resolved_config().color, Color::hex(0xE4E4E7));
    assert!(run.caret_fill.is_some(), "the caller's caret landed");
    assert!(run.selection_fill.is_some(), "the caller's band landed");
    assert_eq!(run.max_chars, Some(64));
}

#[test]
fn unset_props_take_the_widget_defaults() {
    let spec = FieldSpec {
        initial: String::new(),
        placeholder: None,
        on_input: None,
        single_line: false,
        s: None,
        lh: None,
        weight: None,
        color: None,
        caret_fill: None,
        selection_fill: None,
        max_chars: None,
        w: None,
        h: None,
        fill: None,
        p: None,
        rounded: None,
    };
    let relayed = TextInput(Rc::new(|_: &riode_core::input::InputInfo| {}));
    let run = editable_run(&spec, &relayed);
    assert!(!run.single_line, "TextArea leaves wrapping on");
    assert_eq!(run.max_chars, None, "`max_chars` unset means unbounded");
    // The accent defaults: the caret a solid accent, the band at band strength.
    let caret = run.caret_fill.expect("the widget defaults the caret");
    assert_ne!(caret, Chain::empty(), "a defaulted caret is a real material");
    let band = run.selection_fill.expect("the widget defaults the band");
    assert_ne!(band, Chain::empty(), "a defaulted band is a real material");
    // Nothing invented: unset size keeps the run's own default.
    assert_eq!(run.size, 14.0, "the run's own default size survives");
}

#[test]
fn the_placeholder_run_is_muted_and_never_a_field() {
    let spec = full_spec(true);
    let run = placeholder_run(&spec);
    assert_eq!(run.content.evaluate(), "Type here");
    assert!(!run.editable, "a placeholder is not a field");
    assert!(!run.selectable, "a placeholder never takes selection");
    assert_eq!(
        run.resolved_config().color,
        Color::hex(0x71717A),
        "the placeholder ink is muted"
    );
    assert_eq!(run.size, 14.0, "the placeholder matches the run's metrics");
    assert_eq!(run.weight, 600, "the placeholder matches the run's weight");
    assert!(
        run.caret_fill.is_none(),
        "a placeholder never paints a caret"
    );
}

#[test]
fn the_on_input_relay_forwards_verbatim_and_tracks_emptiness() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let empty = Signal::new(Rc::clone(&runtime), true);
    let seen = Rc::new(RefCell::new(Vec::<String>::new()));
    let observer = Rc::new({
        let seen = Rc::clone(&seen);
        move |next: &str| seen.borrow_mut().push(next.to_string())
    });
    let spec = FieldSpec {
        initial: String::new(),
        placeholder: Some("Type here".to_string()),
        on_input: Some(observer),
        single_line: true,
        s: None,
        lh: None,
        weight: None,
        color: None,
        caret_fill: None,
        selection_fill: None,
        max_chars: None,
        w: None,
        h: None,
        fill: None,
        p: None,
        rounded: None,
    };
    let watch = empty;
    let relayed = relay(&spec, empty);
    relayed.0(&riode_core::input::InputInfo {
        text: "abc".to_string(),
    });
    assert_eq!(
        *seen.borrow(),
        vec!["abc".to_string()],
        "the caller's callback fired with the run's content"
    );
    assert!(!watch.get(), "content arrived: the placeholder branch retired");
    relayed.0(&riode_core::input::InputInfo {
        text: String::new(),
    });
    assert!(watch.get(), "the run emptied again: the placeholder returns");
}

#[test]
fn both_components_declare_the_focused_axis() {
    for name in ["focused"] {
        assert!(declares(<super::super::Input as HasAxes>::AXES, name));
        assert!(declares(
            <super::super::TextArea as HasAxes>::AXES,
            name
        ));
    }
    assert_eq!(
        <super::super::Input as HasAxes>::AXES.len(),
        1,
        "the field declares only what it styles on"
    );
}