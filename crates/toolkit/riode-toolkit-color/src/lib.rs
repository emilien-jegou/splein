// Responsibility: Facade of riode-toolkit-color — the color quantizer.

mod head;
mod quantize;

pub use head::{quantize_file, ColorEvent, ColorQuantizer};
pub use quantize::{median_cut, rescale, Rgb};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Bridge;
use std::cell::RefCell;
use std::rc::Rc;

/// A fresh quantizer head, live: `set_source` decodes and median-cuts on a
/// backend thread; palettes arrive through the bridge onto the reactive
/// thread. Re-setting the source supersedes the in-flight job.
///
/// ```rust,no_run
/// use riode_toolkit_color::use_color_quantizer;
/// use std::{cell::RefCell, path::PathBuf, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let (quantizer, _bridge) = use_color_quantizer(runtime);
///
/// quantizer.set_source(PathBuf::from("wallpaper.png"));
/// quantizer.colors().get();          // 8 colors (depth 3)
/// quantizer.colors().get().first().map(|c| c.hex()); // "#1a1b2e"
/// ```
pub fn use_color_quantizer(
    runtime: Rc<RefCell<ReactiveRuntime>>,
) -> (ColorQuantizer, Bridge<ColorEvent>) {
    let (bridge, sender) = Bridge::channel();
    let head = ColorQuantizer::new(Rc::clone(&runtime));
    bridge.on_event({
        let head = head.clone();
        move |event: &ColorEvent| head.handle(event)
    });
    let head = head.attach_backend(sender);
    (head, bridge)
}
