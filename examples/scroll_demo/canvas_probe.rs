// Responsibility: Read the tile canvas's three numbers back through layout, headless and without a GPU.
//
// A canvas places a cell with three numbers that have to agree — the content box it states, the
// paint translation of the group holding the cells, and the window's origin. This reads them back
// through layout instead of looking at them: cell `(0,0)` must sit `pad` px inside the content box
// at offset zero, and at the box's corner once the viewport is scrolled to `pad`. A wrong sign, a
// missing pad, or a window that reads the content offset as an index offset moves that one number,
// and nothing else in the page says so.
//
// It does not rasterise: no surface, no pipeline, no pixels. `--bin canvas_probe` prints the table
// and exits non-zero when the three disagree.

use std::cell::RefCell;
use std::rc::Rc;

use riode::dsl::IntoElement;
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use scroll_demo::tiles::*;
use scroll_demo::windowed::*;
use riode::prelude::PropsWhen;
use scroll_demo::{TileCanvas_attr, TileCell_attr};

/// The viewport this probe gives the canvas.
const VIEW: (f32, f32) = (800.0, 600.0);

/// A tile count as the `f32` a length is built from.
#[expect(
    clippy::cast_precision_loss,
    reason = "a tile count this small is exact in `f32`"
)]
fn tiles(count: usize) -> f32 {
    count as f32
}

/// What the canvas's box must measure: the dead space, then the whole grid.
fn content() -> f32 {
    TILE_PAD_PX + tiles(TILE_ROWS) * TILE_SIZE
}

fn settle(engine: &mut Engine) {
    for _ in 0..4 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
}

/// Where cell `(0,0)` sits in window coordinates.
fn origin_cell(engine: &Engine) -> Option<(f32, f32)> {
    engine
        .nodes()
        .absolute_rect("cell-0-0")
        .map(|r| (r.x, r.y))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

thread_local! {
    /// The probe's grip on the viewport it just built: the component body is the only place
    /// `use_scroll` can run, and a component cannot return a handle.
    static HANDLE: RefCell<Option<ScrollHandle>> = const { RefCell::new(None) };
}

mod probe {
    use super::*;

    /// The canvas under a two-axis viewport, built through a `#[component]` because a context prop
    /// resolves during node evaluation — a body is where the evaluation node is set.
    #[component]
    pub fn CanvasProbe() -> impl IntoElement {
        let handle = use_scroll(0.0);
        HANDLE.with(|slot| *slot.borrow_mut() = Some(handle.clone()));
        view! {
            <g w=VIEW.0 h=VIEW.1>
                <ScrollView width="fill" height="fill" axis=ScrollAxes::BOTH handle=handle>
                    <TileCanvas
                        rows=TILE_ROWS
                        cols=TILE_COLS
                        tile=TILE_SIZE
                        pad=TILE_PAD_PX
                        cell={|row, col| view! { <TileCell row=row col=col /> }}
                    />
                </ScrollView>
            </g>
        }
    }
}

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || probe::CanvasProbe(PropsWhen::new()).into_element());
    let handle = HANDLE
        .with(|slot| slot.borrow().clone())
        .expect("the probe's component ran and kept its handle");
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 800, 600);
    runtime.borrow_mut().end_build_window(true);
    settle(&mut engine);

    // The up channel: the box states the canvas plus the dead space, and the viewport derives `max`
    // from it. A box short by `pad` would cap the scroll two tiles early — the reachable corner.
    let (max_x, max_y) = (handle.x.max.get(), handle.y.max.get());
    let want_x = content() - VIEW.0;
    let want_y = content() - VIEW.1;

    let parked = origin_cell(&engine).expect("cell (0,0) is mounted at offset 0");
    handle.scroll_to_xy(TILE_PAD_PX, TILE_PAD_PX);
    settle(&mut engine);
    let scrolled = origin_cell(&engine).expect("cell (0,0) is still mounted at the origin offset");
    handle.scroll_to_xy(0.0, 0.0);
    settle(&mut engine);
    let returned = origin_cell(&engine).expect("cell (0,0) is mounted after scrolling back");

    println!(
        "content={:.0} view={:.0}x{:.0} max={max_x:.0}x{max_y:.0} (want {want_x:.0}x{want_y:.0})",
        content(),
        VIEW.0,
        VIEW.1
    );
    println!(
        "cell(0,0) parked at ({:.1},{:.1}) want ({:.1},{:.1})",
        parked.0, parked.1, TILE_PAD_PX, TILE_PAD_PX
    );
    println!(
        "cell(0,0) at content ({:.1},{:.1}) want (0.0,0.0)",
        scrolled.0, scrolled.1
    );
    println!(
        "cell(0,0) back at ({:.1},{:.1}) want ({:.1},{:.1})",
        returned.0, returned.1, TILE_PAD_PX, TILE_PAD_PX
    );

    let ok = near(max_x, want_x)
        && near(max_y, want_y)
        && near(parked.0, TILE_PAD_PX)
        && near(parked.1, TILE_PAD_PX)
        && near(scrolled.0, 0.0)
        && near(scrolled.1, 0.0)
        && near(returned.0, TILE_PAD_PX)
        && near(returned.1, TILE_PAD_PX);
    if ok {
        println!("probe done: the box, the translation and the window origin agree");
    } else {
        println!("probe FAILED: the canvas's three numbers disagree (see the rows above)");
        std::process::exit(1);
    }
}
