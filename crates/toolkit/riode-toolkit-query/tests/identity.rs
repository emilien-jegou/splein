// Responsibility: The cache's identity — one slot per (fingerprint, types), never one per hash.

// `Hash` hashes a struct's fields and not its name, so two key types can fold to
// one `u64`. That used to be enough to make the cache answer one of them with the
// other's entry; these tests are the two halves of "identity is a value with
// equality".

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_query::use_query_client;

/// Two key types whose `Hash` output is identical: `Hash` hashes a struct's
/// fields and not its name, so `Alpha(7)` and `Beta(7)` fold to one `u64`.
#[derive(Clone, Debug, Hash)]
struct Alpha(u64);

#[derive(Clone, Debug, Hash)]
struct Beta(u64);

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

#[test]
fn two_key_types_that_hash_alike_do_not_share_a_slot() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let client = cx.enter_keyed("devtools", use_query_client);

    let alpha = client.entry::<Alpha, u32>(&runtime, Alpha(7), Duration::ZERO);
    let beta = client.entry::<Beta, u32>(&runtime, Beta(7), Duration::ZERO);

    assert!(
        !std::ptr::eq(Rc::as_ptr(&alpha) as *const u8, Rc::as_ptr(&beta) as *const u8),
        "one fingerprint over two key types is two entries, not one shared slot"
    );
    assert_eq!(client.len(), 2, "both are cached under their own identity");
    assert_eq!(alpha.key().0, 7);
    assert_eq!(beta.key().0, 7);
}

#[test]
fn a_live_entry_is_never_overwritten_by_a_second_lookup() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let client = cx.enter_keyed("devtools", use_query_client);

    let first = client.entry::<Alpha, u32>(&runtime, Alpha(7), Duration::ZERO);
    first.data().set(Some(42));

    // The same identity again: the cached entry answers, and nothing inserts over
    // it — an insert here would be the collision path handing one caller's value
    // to a key that never asked for it.
    let again = client.entry::<Alpha, u32>(&runtime, Alpha(7), Duration::ZERO);
    assert!(Rc::ptr_eq(&first, &again), "one slot per identity");
    assert_eq!(again.data().get(), Some(42), "the live value stands");
    assert_eq!(client.len(), 1);
}
