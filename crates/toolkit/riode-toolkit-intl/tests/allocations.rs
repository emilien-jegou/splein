// Responsibility: The allocation budget of a formatting lookup — the parsed locale is the cache key, so a
// table of numbers costs the strings it produces and nothing else.

// A counting allocator, process-global for this test binary only: numbers are what a claim about "no
// allocation per read" has to be proved with, and there is no other way to see them.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_intl::{use_i18n, Locale, NumberStyle};
use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;

fn counted<T>(body: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let value = body();
    (value, ALLOCATIONS.load(Ordering::Relaxed) - before)
}

#[test]
fn a_locale_key_costs_nothing_and_a_tag_costs_a_string() {
    let locale = Locale::parse("fr-CA").expect("a valid tag");

    // The cache key: subtags, hashed in place.
    let (_, allocations) = counted(|| {
        for _ in 0..1_000 {
            black_box(locale.key());
        }
    });
    // Constant, not zero: the first call may page in something lazily. What must not happen is a count
    // that grows with the number of lookups, which is what a `String` per key would give.
    assert!(
        allocations < 10,
        "a thousand lookups share a constant number of allocations: {allocations}"
    );

    // The display form: a `String` per call, which is why nothing in the formatter cache may call it.
    let (_, allocations) = counted(|| {
        for _ in 0..1_000 {
            black_box(locale.tag());
        }
    });
    assert!(
        allocations >= 1_000,
        "`tag()` is the allocating form, by design: {allocations}"
    );
}

#[test]
fn a_thousand_formatted_numbers_do_not_cost_a_thousand_extra_allocations() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let i18n = cx.enter_keyed("panel", || {
        use_i18n()
            .default_locale(Locale::parse("de").expect("a valid tag"))
            .call()
    });

    // Warm: the formatter is built on the first format, which loads CLDR data and allocates freely.
    black_box(i18n.number(1_234.5, NumberStyle::Decimal));

    let (_, allocations) = counted(|| {
        for value in 0..1_000 {
            black_box(i18n.number(value as f64 + 0.5, NumberStyle::Decimal));
        }
    });
    // Two per call, measured: the neutral decimal literal this crate builds, and the returned `String`. The
    // third used to be the locale tag — a `String` per call purely to *look the formatter up* — and a fourth
    // was ICU's own parse of that tag. Anything at or above three per call means one of them is back.
    assert!(
        allocations < 3_000,
        "a warmed lookup costs the literal and the result, nothing more: {allocations} for 1000 calls"
    );
}
