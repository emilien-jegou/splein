// Responsibility: Regression tests for double signal-call findings and their non-signal lookalikes.

use super::fixture::Fixture;

#[test]
fn an_accessor_returning_signal_called_twice_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "struct Handle;\nimpl Handle {\n    fn offset(&self) -> Signal<f32> { todo!() }\n}\nfn read(handle: &Handle) {\n    let now = handle.offset()();\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:double-signal-call".to_string()]
    );
}

#[test]
fn a_parenthesized_signal_field_called_is_a_site() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "struct Channel {\n    offset: Signal<f32>,\n}\nfn read(y: Channel) {\n    let now = (y.offset)();\n}\n",
    )]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:double-signal-call".to_string()]
    );
}

#[test]
fn signal_method_declaration_can_be_in_another_file() {
    let fixture = Fixture::new(&[
        (
            "crates/app/src/handle.rs",
            "impl Handle {\n    fn offset(&self) -> Signal<f32> { todo!() }\n}\n",
        ),
        (
            "crates/app/src/view.rs",
            "fn read(handle: &Handle) {\n    let now = handle.offset()();\n}\n",
        ),
    ]);

    assert_eq!(
        fixture.checks(),
        vec!["practice:double-signal-call".to_string()]
    );
}

#[test]
fn explicit_get_reads_are_not_sites() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "struct Channel {\n    offset: Signal<f32>,\n}\nimpl Handle {\n    fn offset(&self) -> Signal<f32> { todo!() }\n}\nfn read(handle: &Handle, y: Channel) {\n    let a = handle.offset().get();\n    let b = y.offset.get();\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

#[test]
fn local_signal_get_and_call_reads_are_both_allowed() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn read(count: Signal<u32>) {\n    let a = count();\n    let b = count.get();\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

#[test]
fn callable_fields_and_text_are_not_signal_reads() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "struct Callbacks {\n    action: Box<dyn Fn()>,\n}\nfn run(callbacks: Callbacks) {\n    (callbacks.action)();\n    let hint = \"handle.offset()()\";\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}

#[test]
fn ordinary_get_methods_are_not_sites() {
    let fixture = Fixture::new(&[(
        "crates/app/src/lib.rs",
        "fn read(map: &Map) {\n    let value = map.get(key);\n}\n",
    )]);

    assert!(fixture.findings().is_empty());
}
