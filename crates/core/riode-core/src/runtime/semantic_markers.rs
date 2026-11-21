//! Typed, opt-in semantic timing probes for benchmark collection.
//!
//! Probes are synchronous and thread-confined: create and drop them on the
//! engine frame thread. They accumulate inclusive host CPU nanoseconds for the
//! current frame; different markers are independent and must not be summed as
//! if they were mutually exclusive phases.

use std::{
    cell::Cell,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicU8, Ordering},
    time::Instant,
};

static DEMANDED_MARKERS: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum Marker {
    TextCache,
    LayoutResolve,
    RasterBatch,
    GpuUpload,
    EventDispatch,
}

impl Marker {
    pub const ALL: [Self; 5] = [
        Self::TextCache,
        Self::LayoutResolve,
        Self::RasterBatch,
        Self::GpuUpload,
        Self::EventDispatch,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::TextCache => "text_cache",
            Self::LayoutResolve => "layout_resolve",
            Self::RasterBatch => "raster_batch",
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
        .fold(0_u8, |mask, marker| mask | (1 << (*marker as u8)));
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
    let bit = 1_u8 << (marker as u8);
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
        let elapsed = started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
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
        set_demanded_markers(&[]);
    }
}
