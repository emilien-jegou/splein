// Responsibility: UI component library exporting the hot-reloadable root entry point.

pub mod view;

pub use view::Page;

riode::define_hot_ui!(view::Page);

// Offline probe of the reactive engine: no window, frame-by-frame stepping.
// Not a visual verdict — this validates that clock ticks propagate to bound
// properties at all. The demos' look remains the human's call.
#[cfg(test)]
mod reactive_probe {
    use riode::prelude::*;
    use riode::reactive::ReactiveRuntime;
    use riode_shader::Fill;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[component]
    fn ProbePage() -> impl IntoElement {
        let clock = use_frame_clock();
        let y = clock.map(|secs: f64| {
            let phase = (secs % 2.0) / 2.0;
            let tri = if phase < 0.5 { phase * 2.0 } else { 2.0 - phase * 2.0 };
            (tri * 120.0) as f32
        });
        view! {
            <g w="fill" h="fill">
                <g key="mover" absolute scroll_offset_y={y} w=50 h=50 material={Fill::solid(0x7BD88F)} />
            </g>
        }
    }

    fn mover_offset(engine: &Engine) -> Option<f32> {
        engine.with_arena(|arena, root| {
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if arena.get(id).key.as_ref().is_some_and(|k| k.0 == "mover") {
                    return Some(arena.get(id).transform.ty);
                }
                for child in arena.children(id) {
                    stack.push(child);
                }
            }
            None
        })
    }

    #[test]
    fn frame_clock_advances_bound_properties() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("root", || ProbePage().into_element());
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 300, 400);
        runtime.borrow_mut().end_build_window(true);

        // Link 1: the frame clock's ticker actually registered.
        let t0 = runtime.borrow().ticker_count();
        assert!(t0 >= 1, "no tickers registered after root build ({t0})");

        engine.advance(1.0 / 60.0);
        engine.frame();
        let y1 = mover_offset(&engine).expect("mover mounted");

        for _ in 0..30 {
            engine.advance(1.0 / 60.0);
            engine.frame();
        }

        // Link 2: the reactive tick ran (frame_seconds advances per tick call).
        let secs = runtime.borrow().frame_seconds();
        assert!(secs > 0.3, "reactive::tick never ran: frame_seconds={secs}");

        // Link 3: the tickers survived (not retired mid-run).
        let t1 = runtime.borrow().ticker_count();
        assert!(t1 >= 1, "tickers vanished during the run: {t0} -> {t1}");

        // Link 4: the bound property followed.
        let y2 = mover_offset(&engine).expect("mover still mounted");
        assert!((y2 - y1).abs() > 1.0, "bound offset did not move: {y1} -> {y2}");
    }
}
