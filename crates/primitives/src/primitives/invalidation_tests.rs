// Responsibility: The class table: what can invalidate each shipped primitive kind, asserted
// against the declarations the engine actually executes from.

//! A retained composite decides what to re-check from the paint's own invalidation set, so the
//! set is a promise every primitive makes whether or not it thinks about it. This asserts the
//! promise per shipped kind, and names the kind in the failure: the interesting failure is not a
//! wrong bit, it is a primitive that changed what it samples and now says so in only one place.
//!
//! Two spellings of the same fact are checked — the classes, and, for the ones that sample the
//! parent, that the chain agrees it needs the capture at all. The second is what a new port would
//! break: a shader that reads the backdrop through a helper rather than through `Needs`.

use riode_core::foundation::{BlendMode, Chain, Color, Invalidation, LayerPaint, Pass};

use super::blur::Blur;
use super::effects::opacity::Opacity;
use super::fill::Fill;
use super::glass::{Glass, GlassBackend};
use super::stroke::Stroke;

/// The class set, by the name the engine stores.
const OWN: Invalidation = Invalidation::OWN;

fn chain(pass: impl Pass) -> Chain {
    Chain::collect([pass])
}

fn glass(backend: GlassBackend) -> Glass {
    Glass::builder().backend(backend).frost(20.0).build()
}

/// One row: the kind, what it paints, and the classes it must declare.
fn table() -> Vec<(&'static str, LayerPaint, Invalidation)> {
    vec![
        (
            "nothing",
            LayerPaint::default(),
            OWN,
        ),
        (
            "fill in surface",
            LayerPaint {
                surface: Some(chain(Fill::solid(Color::hex(0xFF204060)))),
                ..LayerPaint::default()
            },
            OWN,
        ),
        (
            "opacity as the composite",
            LayerPaint {
                composite: Some(chain(Opacity::new(0.5))),
                ..LayerPaint::default()
            },
            OWN,
        ),
        (
            "stroke above children",
            LayerPaint {
                after_children: Some(chain(Stroke::new(1.0, Color::hex(0xFF000000)))),
                ..LayerPaint::default()
            },
            OWN,
        ),
        (
            "multiply landing",
            LayerPaint {
                composite: Some(chain(BlendMode::Multiply)),
                ..LayerPaint::default()
            },
            OWN.union(Invalidation::CAPTURE),
        ),
        (
            "blur as the composite",
            LayerPaint {
                composite: Some(chain(Blur::new(4.0))),
                ..LayerPaint::default()
            },
            OWN.union(Invalidation::CAPTURE),
        ),
        (
            "glass baseline as the composite",
            LayerPaint {
                composite: Some(chain(glass(GlassBackend::Baseline))),
                ..LayerPaint::default()
            },
            OWN.union(Invalidation::CAPTURE),
        ),
        (
            "glass verbatim as the composite",
            LayerPaint {
                composite: Some(chain(glass(GlassBackend::Verbatim))),
                ..LayerPaint::default()
            },
            OWN.union(Invalidation::CAPTURE),
        ),
        (
            "glass baseline as a surface",
            LayerPaint {
                surface: Some(chain(glass(GlassBackend::Baseline))),
                ..LayerPaint::default()
            },
            OWN.union(Invalidation::CAPTURE),
        ),
    ]
}

#[test]
fn every_shipped_kind_declares_what_invalidates_it() {
    for (kind, paint, want) in table() {
        let got = paint.invalidation();
        assert_eq!(
            got, want,
            "{kind} declares [{got}], and the cache has to re-check [{want}]"
        );
    }
}

#[test]
fn a_capture_reading_kind_also_says_it_needs_the_capture() {
    for (kind, paint, want) in table() {
        let got = paint.invalidation();
        assert_eq!(
            got.contains(Invalidation::CAPTURE),
            paint.reads_backdrop(),
            "{kind} declares [{}] while reads_backdrop says {}",
            got,
            paint.reads_backdrop()
        );
        assert_eq!(
            got.contains(Invalidation::CAPTURE),
            want.contains(Invalidation::CAPTURE),
            "{kind} was expected to {} the capture",
            if want.contains(Invalidation::CAPTURE) { "read" } else { "not read" }
        );
    }
}

/// A pass cannot report its way out of the set: the classes come from `Needs`, so an empty
/// declaration is not an option a primitive has.
#[test]
fn the_mask_is_never_empty() {
    for (kind, paint, _) in table() {
        assert!(
            !paint.invalidation().is_empty(),
            "{kind} declares nothing, so a cache would keep it forever"
        );
        assert!(paint.invalidation().contains(Invalidation::PARAMS));
        assert!(paint.invalidation().contains(Invalidation::SCALE));
    }
}
