//! Typed, opt-in semantic timing probes for benchmark collection.
//!
//! Probes are synchronous and thread-confined: create and drop them on the
//! engine frame thread. They accumulate inclusive host CPU nanoseconds for the
//! current frame; different markers are independent and must not be summed as
//! if they were mutually exclusive phases.

use super::imports::narrow;
use std::{
    cell::Cell,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicU16, Ordering},
    time::Instant,
};

static DEMANDED_MARKERS: AtomicU16 = AtomicU16::new(0);

/// One probe site, as a demandable id.
///
/// `TextCache` and `TextShape` are the one pair that is not a partition of unrelated work: the first
/// spans the shaping funnel (one cache lookup, and a shape when the lookup misses), the second spans
/// the shape alone. Read together they answer the question the proportionality audit could only argue
/// about — how much of a text page's funnel is the work and how much is finding out there is none —
/// and a report that has one without the other is reading the two costs as one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum Marker {
    TextCache,
    TextShape,
    ReactiveUpdate,
    LayoutResolve,
    TickerAdvance,
    PostLayout,
    RasterBatch,
    GlyphRaster,
    GpuUpload,
    EventDispatch,
}

impl Marker {
    pub const ALL: [Self; 10] = [
        Self::TextCache,
        Self::TextShape,
        Self::ReactiveUpdate,
        Self::LayoutResolve,
        Self::TickerAdvance,
        Self::PostLayout,
        Self::RasterBatch,
        Self::GlyphRaster,
        Self::GpuUpload,
        Self::EventDispatch,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::TextCache => "text_cache",
            Self::TextShape => "text_shape",
            Self::ReactiveUpdate => "reactive_update",
            Self::LayoutResolve => "layout_resolve",
            Self::TickerAdvance => "ticker_advance",
            Self::PostLayout => "post_layout",
            Self::RasterBatch => "raster_batch",
            Self::GlyphRaster => "glyph_raster",
            Self::GpuUpload => "gpu_upload",
            Self::EventDispatch => "event_dispatch",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|marker| marker.id() == id)
    }
}

/// Per-frame inclusive timing totals and call counts, in enum order.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MarkerSamples {
    duration_ns: [u64; Marker::ALL.len()],
    calls: [u64; Marker::ALL.len()],
}

impl MarkerSamples {
    pub const fn duration_ns(self, marker: Marker) -> Option<u64> {
        if self.calls[marker as usize] == 0 {
            None
        } else {
            Some(self.duration_ns[marker as usize])
        }
    }

    pub const fn calls(self, marker: Marker) -> u64 {
        self.calls[marker as usize]
    }
}

thread_local! {
    static FRAME_SAMPLES: Cell<MarkerSamples> = const { Cell::new(MarkerSamples {
        duration_ns: [0; Marker::ALL.len()],
        calls: [0; Marker::ALL.len()],
    }) };
}

/// Set the process-wide demand mask for the active benchmark recorder.
///
/// This is intended for the benchmark integration, not ordinary application
/// code. Only one recorder may own semantic collection in a process.
pub fn set_demanded_markers(markers: &[Marker]) {
    let mask = markers
        .iter()
        .fold(0_u16, |mask, marker| mask | (1 << (*marker as u8)));
    DEMANDED_MARKERS.store(mask, Ordering::Relaxed);
}

/// A synchronous scoped probe. Undemanded markers produce an inactive guard.
#[must_use = "the guard records the measured scope when dropped"]
pub struct Probe {
    marker: Marker,
    started: Option<Instant>,
    _thread_confined: PhantomData<Rc<()>>,
}

/// Begin a semantic timing scope. When the marker is not demanded, this is a
/// single relaxed atomic read and an inactive guard.
#[inline]
pub fn probe(marker: Marker) -> Probe {
    let bit = 1_u16 << (marker as u8);
    let active = DEMANDED_MARKERS.load(Ordering::Relaxed) & bit != 0;
    Probe {
        marker,
        started: active.then(Instant::now),
        _thread_confined: PhantomData,
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let Some(started) = self.started.take() else {
            return;
        };
        let elapsed = narrow::nanos(started.elapsed().as_nanos());
        let index = self.marker as usize;
        FRAME_SAMPLES.with(|samples| {
            let mut current = samples.get();
            current.duration_ns[index] = current.duration_ns[index].saturating_add(elapsed);
            current.calls[index] = current.calls[index].saturating_add(1);
            samples.set(current);
        });
    }
}

/// Take and clear the current thread's semantic timing samples.
///
/// Call once after the frame's synchronous engine work has completed. Samples
/// from other threads are intentionally not attributed to this frame.
pub fn take_frame_samples() -> MarkerSamples {
    FRAME_SAMPLES.with(|samples| samples.replace(MarkerSamples::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_only_accumulate_for_demanded_markers_and_drain_per_frame() {
        set_demanded_markers(&[Marker::LayoutResolve]);
        {
            let _probe = probe(Marker::LayoutResolve);
        }
        {
            let _probe = probe(Marker::TextCache);
        }
        let samples = take_frame_samples();
        assert_eq!(samples.calls(Marker::LayoutResolve), 1);
        assert!(samples.duration_ns(Marker::LayoutResolve).is_some());
        assert_eq!(samples.calls(Marker::TextCache), 0);
        assert_eq!(take_frame_samples(), MarkerSamples::default());

        set_demanded_markers(&Marker::ALL);
        for marker in Marker::ALL {
            let _probe = probe(marker);
        }
        let samples = take_frame_samples();
        for marker in Marker::ALL {
            assert_eq!(samples.calls(marker), 1, "{}", marker.id());
            assert_eq!(Marker::from_id(marker.id()), Some(marker));
        }
        assert_eq!(Marker::from_id("not_a_marker"), None);
        set_demanded_markers(&[]);
    }
}
