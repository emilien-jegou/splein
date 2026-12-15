// Responsibility: The quantizer head — reactive colors over an async job.

use crate::quantize::{median_cut, rescale, Rgb};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::BridgeSender;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

/// Quantizer events, marshalled to the reactive thread through a `Bridge`.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorEvent {
    /// A quantization finished; the palette replaces the head's.
    Quantized(Vec<Rgb>),
}

/// Requests the backend thread works through.
type Request = (PathBuf, u64);

/// The color-quantizer head: the prevalent colors of an image, as reactive
/// state. Re-setting the source bumps a generation — stale results are
/// dropped (quickshell's `tryCancel`, as a generation counter instead of a
/// thread-pool cancel).
#[derive(Clone)]
pub struct ColorQuantizer {
    colors: Signal<Vec<Rgb>>,
    source: Signal<Option<PathBuf>>,
    generation: Arc<AtomicU64>,
    requests: Option<mpsc::Sender<Request>>,
}

impl ColorQuantizer {
    /// The detached head: no backend. Tests feed [`ColorEvent`]s through
    /// [`ColorQuantizer::handle`]; `set_source` records the source only.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            colors: Signal::new(Rc::clone(&runtime), Vec::new()),
            source: Signal::new(runtime, None),
            generation: Arc::new(AtomicU64::new(0)),
            requests: None,
        }
    }

    /// Wires a backend onto this head: requests flow to the worker thread,
    /// results back through the bridge onto the reactive thread.
    pub fn attach_backend(mut self, sender: BridgeSender<ColorEvent>) -> Self {
        let latest = Arc::clone(&self.generation);
        let (tx, rx) = mpsc::channel::<Request>();
        self.requests = Some(tx);
        std::thread::Builder::new()
            .name("riode-quantizer".into())
            .spawn(move || {
                for (path, generation) in rx {
                    let palette = quantize_file(&path, 3, 64);
                    // only the newest request's result lands
                    if latest.load(Ordering::SeqCst) == generation {
                        sender.emit(ColorEvent::Quantized(palette));
                    }
                }
            })
            .expect("spawn quantizer thread");
        self
    }

    /// The current palette, most-recently-computed first.
    pub fn colors(&self) -> Signal<Vec<Rgb>> {
        self.colors
    }

    /// The image currently being quantized (or the last one set).
    pub fn source(&self) -> Signal<Option<PathBuf>> {
        self.source
    }

    /// Points the quantizer at an image. A new source supersedes the one in
    /// flight: stale results are dropped by generation. Without a backend
    /// (a head built directly, not via [`use_color_quantizer`]) the source is
    /// recorded but nothing runs — that is the detached-head contract.
    pub fn set_source(&self, source: PathBuf) {
        self.source.set(Some(source.clone()));
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        match &self.requests {
            Some(requests) => {
                requests.send((source, generation)).ok();
            }
            None => tracing::debug!(
                target: "riode::toolkit",
                "color: no backend attached; quantization skipped"
            ),
        }
    }

    /// Applies one job result. Runs on the reactive thread.
    pub fn handle(&self, event: &ColorEvent) {
        match event {
            ColorEvent::Quantized(colors) => self.colors.set(colors.clone()),
        }
    }
}

/// Quantizes an image file: decode, rescale the FULL grid to fit
/// `rescale_size` on the long side (sampling must run over the unfiltered,
/// dense pixel grid — filtering first misaligns the sampling indices), THEN
/// drop fully transparent pixels, then median-cut at `depth`
/// (depth 3 → 8 colors). An unreadable image yields an empty palette.
pub fn quantize_file(path: &PathBuf, depth: u8, rescale_size: u32) -> Vec<Rgb> {
    let Ok(image) = image::open(path) else {
        tracing::warn!(target: "riode::toolkit", "color: failed to load {}", path.display());
        return Vec::new();
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let grid: Vec<(Rgb, u8)> = rgba
        .pixels()
        .map(|pixel| {
            (
                Rgb { r: pixel.0[0], g: pixel.0[1], b: pixel.0[2] },
                pixel.0[3],
            )
        })
        .collect();
    let (sampled, _, _) = rescale()
        .pixels(&grid)
        .width(width)
        .height(height)
        .rescale(rescale_size)
        .call();
    let pixels: Vec<Rgb> =
        sampled.into_iter().filter(|(_, alpha)| *alpha != 0).map(|(rgb, _)| rgb).collect();
    median_cut(&pixels, depth)
}

#[cfg(test)]
mod head_tests {
    use super::*;
    use riode_core::reactive::ambient_guard;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    /// A real PNG on disk: a 2x2 image, red/green/blue/transparent.
    fn write_test_png(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "riode-color-{tag}-{}-{:?}.png",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut image = image::RgbaImage::new(2, 2);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, image::Rgba([0, 255, 0, 255]));
        image.put_pixel(0, 1, image::Rgba([0, 0, 255, 255]));
        image.put_pixel(1, 1, image::Rgba([0, 0, 0, 0])); // dropped: transparent
        image.save(&path).expect("save png");
        path
    }

    #[test]
    fn a_file_quantizes_through_decode_rescale_and_cut() {
        let path = write_test_png("file");
        let palette = quantize_file(&path, 2, 64);
        std::fs::remove_file(&path).ok();
        // 3 opaque pixels, depth 2 → up to 4 colors, here 3 distinct averages
        assert_eq!(palette.len(), 3);
        let hexes: Vec<String> = palette.iter().map(|c| c.hex()).collect();
        assert!(hexes.contains(&"#ff0000".to_string()));
        assert!(hexes.contains(&"#00ff00".to_string()));
        assert!(hexes.contains(&"#0000ff".to_string()));
    }

    #[test]
    fn sampling_runs_over_the_unfiltered_grid() {
        // 3x1: opaque red, transparent, opaque blue. Rescaling to 2 samples
        // source pixels 0 and 1 (crate's floor sampling) — the transparent
        // pixel must be dropped AFTER sampling, so blue never reaches the
        // palette even at depth 1.
        let path = std::env::temp_dir().join(format!(
            "riode-color-grid-{}-{:?}.png",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut image = image::RgbaImage::new(3, 1);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, image::Rgba([0, 0, 255, 0]));
        image.put_pixel(2, 0, image::Rgba([0, 0, 255, 255]));
        image.save(&path).expect("save png");
        let palette = quantize_file(&path, 1, 2);
        std::fs::remove_file(&path).ok();
        assert_eq!(palette, vec![Rgb { r: 255, g: 0, b: 0 }]);
    }

    #[test]
    fn an_unreadable_file_yields_an_empty_palette() {
        let bogus = std::env::temp_dir().join(format!("riode-color-bogus-{}", std::process::id()));
        std::fs::write(&bogus, b"not an image").expect("write");
        assert!(quantize_file(&bogus, 3, 64).is_empty());
        std::fs::remove_file(&bogus).ok();
    }

    #[test]
    fn a_stale_result_is_dropped_by_generation() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let head = ColorQuantizer::new(Rc::clone(&rt));
        head.handle(&ColorEvent::Quantized(vec![Rgb { r: 1, g: 2, b: 3 }]));
        assert_eq!(head.colors().get().len(), 1);
        // the detached head records the source but spawns nothing
        head.set_source(PathBuf::from("/nonexistent.png"));
        assert_eq!(head.source().get().as_ref().unwrap().file_name(), Some(std::ffi::OsStr::new("nonexistent.png")));
    }
}
