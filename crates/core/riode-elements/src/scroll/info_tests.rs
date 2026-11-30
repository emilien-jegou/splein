// Single responsibility: Tests for the scroll reader.

use super::*;
use riode_core::reactive::ambient_guard;
use riode_core::reactive::hooks::Cx;
use std::cell::RefCell;

#[test]
fn progress_tracks_offset_over_max_and_dir_records_the_last_move() {
    let rt = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::default()));
    let cx = Cx::new(Rc::clone(&rt));
    let _ambient = ambient_guard(&rt);
    let (offset, max, info) = cx.enter_keyed("view", || {
        let offset = riode_core::reactive::use_signal(0.0);
        let max = riode_core::reactive::use_signal(0.0);
        let info = use_scroll_info(offset, max);
        (offset, max, info)
    });
    assert_eq!(info.progress.get(), 0.0, "unknown max reads as no progress");
    max.set(200.0);
    offset.set(50.0);
    assert_eq!(info.progress.get(), 0.25);
    assert_eq!(info.dir.get(), 1.0);
    offset.set(20.0);
    assert_eq!(info.progress.get(), 0.1);
    assert_eq!(info.dir.get(), -1.0);
}

#[test]
fn the_info_recalls_across_rebuilds_so_dir_survives() {
    let rt = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::default()));
    let cx = Cx::new(Rc::clone(&rt));
    let _ambient = ambient_guard(&rt);
    // A rebuild re-runs the same body: same hooks, same slots, same order.
    let body = || {
        let offset = riode_core::reactive::use_signal(0.0);
        let max = riode_core::reactive::use_signal(100.0);
        use_scroll_info(offset, max)
    };
    let first = cx.enter_keyed("view", body);
    first.offset.set(40.0);
    assert_eq!(first.dir.get(), 1.0);
    let second = cx.enter_keyed("view", body);
    assert_eq!(second.dir.get(), 1.0, "the recalled info keeps its direction");
    assert_eq!(second.progress.get(), 0.4);
}
