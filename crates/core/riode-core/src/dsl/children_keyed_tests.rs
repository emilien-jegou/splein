// Responsibility: Proof that a keyed child's identity is the key value and its type, not the text
// the key prints as.

// A keyed list used to identify a row by `key.to_string()`, so two keys of
// different types that rendered one word shared a scope — the second row read the
// first one's state, and a component that changed the key type quietly kept the
// other one's hooks. These are the two halves of "identity is a value": distinct
// keys are distinct scopes, and one key keeps its scope across builds.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use super::super::super::reactive::hooks::{use_signal, Cx};
use super::super::super::reactive::{ambient_guard, ReactiveRuntime};

/// Two key types that render one word: their `Debug` is their number, which is
/// what the identity layer used to compare.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Alpha(u64);

#[derive(Clone, PartialEq, Eq, Hash)]
struct Beta(u64);

impl fmt::Debug for Alpha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Debug for Beta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::default()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

#[test]
fn two_distinct_keys_with_one_display_form_do_not_share_state() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let alpha = cx.enter_keyed(Alpha(7), || use_signal(0u32));
    let beta = cx.enter_keyed(Beta(7), || use_signal(0u32));

    assert_ne!(
        alpha.id(),
        beta.id(),
        "two keys that print alike are two scopes"
    );
    alpha.set(1);
    assert_eq!(beta.get(), 0, "one row's write is not the other's");
}

#[test]
fn the_same_key_across_rebuilds_keeps_its_state() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_keyed(Alpha(7), || use_signal(0u32));
    first.set(41);
    // The next build enters the same key: the row must find the state it left.
    let again = cx.enter_keyed(Alpha(7), || use_signal(0u32));
    assert_eq!(again.id(), first.id(), "one key, one scope");
    assert_eq!(again.get(), 41, "the rebuild recalled the state");

    // A different key of the same type is a different row.
    let other = cx.enter_keyed(Alpha(8), || use_signal(0u32));
    assert_ne!(other.id(), first.id());
    assert_eq!(other.get(), 0);
}
