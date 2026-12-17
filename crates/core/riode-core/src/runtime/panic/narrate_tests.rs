// Responsibility: Proof that the terminal block says what a panic needs, in a shape a parser
// finds, and says nothing twice.

use super::super::incident::{Incident, Site};
use super::narrate::{render, render_repeat, Ink};

/// An incident shaped like the one a caught panic produces.
fn card_incident() -> Incident {
    let site = Site {
        boundary: "Card",
        chain: "frame > reconcile > Card".to_string(),
        origin: "crates/app/src/view.rs:71:5".to_string(),
        location: "crates/app/src/view.rs:88:9".to_string(),
        thread: "main".to_string(),
    };
    Incident::panic(site, "called `Option::unwrap()` on a `None` value")
        .with_detail("0: app::view::Card\n   at crates/app/src/view.rs:88\n1: riode::dsl::reconcile")
}

#[test]
fn a_terminal_report_leads_with_the_standard_shape() {
    let text = render(&card_incident(), Ink::Pretty);
    // std's shape, not std's bytes: the leading newline and `<unnamed>` are
    // matched, the OS thread id is not reachable from stable code, so the head
    // names the thread instead. What has to hold is that the head places the
    // location where every parser looks for it.
    assert!(
        text.starts_with(
            "\n\u{1b}[1;31mthread 'main' panicked at crates/app/src/view.rs:88:9:\u{1b}[0m\n\
             \u{1b}[1;31mcalled `Option::unwrap()` on a `None` value\u{1b}[0m\n"
        ),
        "the head is the standard shape, coloured as whole lines: {text:?}"
    );
    assert!(
        text.contains("\u{1b}[1;31mriode\u{1b}[0m · panic context\n"),
        "the block names itself after the head: {text:?}"
    );
    // The stack rides the frame that names it, so one frame is one line — and on
    // a terminal the number and the location are dimmed, the words untouched.
    assert!(
        text.contains("\u{1b}[2m0:\u{1b}[0m app::view::Card \u{1b}[2;36m(crates/app/src/view.rs:88)\u{1b}[0m"),
        "the location rides its frame: {text:?}"
    );
    assert!(text.contains("chain"), "the chain row is present: {text:?}");
    assert!(
        text.contains("origin"),
        "the boundary's own caller is named: {text:?}"
    );
    assert!(text.ends_with('\n'), "a block ends with its own newline");
}

/// A thread nobody named reads the way std reads it, not as an empty field.
#[test]
fn an_unnamed_thread_reads_as_std_writes_it() {
    let mut incident = card_incident();
    incident.site.thread.clear();
    let text = render(&incident, Ink::Plain);
    assert!(
        text.contains("\nthread '<unnamed>' panicked at "),
        "{text:?}"
    );
    assert!(text.contains("  thread  <unnamed>"), "{text:?}");
}

/// A multi-line payload is one message, not a shape the renderer re-wraps.
#[test]
fn a_multi_line_message_survives_untouched() {
    let mut incident = card_incident();
    incident.message = "first line\nsecond line".to_string();
    let text = render(&incident, Ink::Plain);
    assert!(
        text.contains(":\nfirst line\nsecond line\nriode: panic context\n"),
        "{text:?}"
    );
}

#[test]
fn the_message_appears_exactly_once() {
    let text = render(&card_incident(), Ink::Plain);
    assert_eq!(
        text.matches("called `Option::unwrap()`").count(),
        1,
        "one writer, one message: {text:?}"
    );
}

#[test]
fn a_piped_report_is_plain_aligned_and_free_of_escapes() {
    let text = render(&card_incident(), Ink::Plain);
    assert!(
        text.starts_with("\nthread 'main' panicked at crates/app/src/view.rs:88:9:\n"),
        "{text:?}"
    );
    assert!(!text.contains('\u{1b}'), "no escapes down a pipe: {text:?}");
    assert!(text.contains("  chain   frame > reconcile > Card"), "{text:?}");
    assert!(text.contains("  thread  main"), "{text:?}");
}

#[test]
fn a_long_stack_is_cut_with_a_count_of_what_was_hidden() {
    let frames: Vec<String> = (0..20).map(|index| format!("{index}: frame{index}")).collect();
    let stack = frames.join("\n");
    let site = Site {
        boundary: "frame",
        chain: "frame".to_string(),
        origin: String::new(),
        location: "src/view.rs:1:1".to_string(),
        thread: "main".to_string(),
    };
    let incident = Incident::panic(site, "boom").with_detail(stack);
    let text = render(&incident, Ink::Pretty);
    assert!(text.contains("frame9"), "{text:?}");
    assert!(!text.contains("frame10"), "past the visible window: {text:?}");
    assert!(text.contains("… 10 more"), "{text:?}");
}

/// A repeat is one line: no head, no stack, and it says how many.
#[test]
fn a_repeat_is_one_line_without_a_head_or_a_stack() {
    let text = render_repeat(&card_incident(), 412, Ink::Plain);
    assert!(text.starts_with("riode: still failing ×412\n"), "{text:?}");
    assert!(
        text.contains("  where   crates/app/src/view.rs:88:9"),
        "{text:?}"
    );
    assert!(
        text.contains("  chain   frame > reconcile > Card"),
        "{text:?}"
    );
    assert!(
        !text.contains("panicked at"),
        "a repeat is not an announcement: {text:?}"
    );
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert_eq!(text.lines().count(), 4, "one line and three rows: {text:?}");
}

#[test]
fn a_repeat_on_a_terminal_carries_the_colour() {
    let text = render_repeat(&card_incident(), 10, Ink::Pretty);
    assert!(
        text.starts_with("\u{1b}[1;31mriode\u{1b}[0m · still failing ×10\n"),
        "{text:?}"
    );
}

/// The raw stack starts inside the hook. A report starts at the panic.
#[test]
fn the_stack_starts_where_the_panic_did_not_at_the_hook() {
    let stack = "\
0: riode_core::runtime::panic::capture::full_stack
   at src/runtime/panic/capture.rs:106
1: riode_core::runtime::panic::hook::run
   at src/runtime/panic/hook.rs:85
2: std::panicking::panic_with_hook
   at std/src/panicking.rs:819
3: __rustc::rust_begin_unwind
   at std/src/panicking.rs:676
4: core::panicking::panic_fmt
   at core/src/panicking.rs:80
5: app::view::card
   at crates/app/src/view.rs:88";
    let site = Site {
        boundary: "Card",
        chain: "frame > Card".to_string(),
        origin: "crates/app/src/view.rs:71:5".to_string(),
        location: "crates/app/src/view.rs:88:9".to_string(),
        thread: "main".to_string(),
    };
    let incident = Incident::panic(site, "boom").with_detail(stack);
    let text = render(&incident, Ink::Plain);
    assert!(
        text.contains("          0: app::view::card (crates/app/src/view.rs:88)"),
        "the panic site is the first frame, and it is numbered first: {text:?}"
    );
    assert!(
        !text.contains("full_stack") && !text.contains("hook::run"),
        "the capture is not the stack: {text:?}"
    );
    assert!(
        !text.contains("std::panicking::") && !text.contains("core::panicking::"),
        "the machinery is not the stack either: {text:?}"
    );
}

/// A toolchain's own source is unopenable and repeats the symbol beside it.
#[test]
fn a_language_internal_location_is_left_out_of_the_stack() {
    let stack = "\
0: <core::cell::RefCell<T>>::borrow_mut
   at /nix/store/hash-rust-nightly/lib/rustlib/src/rust/library/core/src/cell.rs:1227:25
1: riode_core::dsl::component::build
   at ./crates/core/riode-core/src/dsl/component.rs:150:18
2: alloc::vec::Vec<T>::push
   at /rustc/0abfedbc7cd4e725f126913880c95800394f7c37/library/alloc/src/vec/mod.rs:22:9";
    let site = Site {
        boundary: "frame",
        chain: "frame".to_string(),
        origin: String::new(),
        location: "./crates/core/riode-core/src/dsl/component.rs:150:18".to_string(),
        thread: "main".to_string(),
    };
    let incident = Incident::panic(site, "boom").with_detail(stack);
    let text = render(&incident, Ink::Plain);
    assert!(
        !text.contains("/rustc/"),
        "the toolchain's build directory is not a path a reader can open: {text:?}"
    );
    assert!(
        !text.contains("lib/rustlib/src/rust"),
        "nor is the nix store's copy of it: {text:?}"
    );
    assert!(
        text.contains("0: <core::cell::RefCell<T>>::borrow_mut\n"),
        "the symbol that says which std function it was stays: {text:?}"
    );
    assert!(
        text.contains("1: riode_core::dsl::component::build (./crates/core/riode-core/src/dsl/component.rs:150:18)"),
        "the app's own frame keeps its path, because that one is clickable: {text:?}"
    );
}
