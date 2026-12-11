// Responsibility: Per-pass GPU spans — one timestamp pair per pass, resolved a frame later, never mapped now.

//! GPU time, measured where it happens and read a frame late.
//!
//! Every pass the frame begins writes a timestamp pair into one shared `QuerySet`; the encoder
//! resolves the pair into a buffer at the end of the frame, and the values are mapped at the start
//! of the *next* frame. That delay is the whole design: a same-frame map is a blocking wait on the
//! GPU, and a measurement that stalls the thing it measures is worse than no measurement.
//!
//! Absent [`wgpu::Features::TIMESTAMP_QUERY`] every accessor here answers `None`. A zero would be
//! indistinguishable from "this pass took no time", and the two facts could not be further apart.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::imports::counts;

/// Bytes one timestamp occupies in a resolved buffer. Fixed by the spec, not by the backend.
/// One timestamp, in bytes — the width a mapped readback buffer is chunked by.
///
/// A const generic needs a `usize`, and the constant it comes from is a byte size: stating it
/// as both keeps the cast out of the loop.
const TIMESTAMP_WORDS: usize = 8;

const TIMESTAMP_SIZE: u64 = TIMESTAMP_WORDS as u64;

/// Passes per frame that can be instrumented. A frame opens 17 on the busiest workload measured so
/// far; this is headroom, not a budget, and a frame that exceeds it silently stops recording rather
/// than allocating mid-frame.
pub(crate) const MAX_MARKS: u32 = 96;

/// Which pass a span belongs to. Fixed rather than per-pass-instance because the question the
/// numbers answer is "where did the frame's GPU time go", and "a layer pass" is an answer while
/// "layer pass #7" is not.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GpuPhase {
    Scene,
    Layer,
    Chain,
    Composite,
    Restore,
    Backdrop,
    Overlay,
    Blit,
}

impl GpuPhase {
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Scene => 0,
            Self::Layer => 1,
            Self::Chain => 2,
            Self::Composite => 3,
            Self::Restore => 4,
            Self::Backdrop => 5,
            Self::Overlay => 6,
            Self::Blit => 7,
        }
    }
}

/// The slot order `GpuPhase` uses, so a phase can be summed without a `match` per timestamp.
fn from_slots(slots: [Option<u64>; 8]) -> riode_core::runtime::GpuPassTimes {
    riode_core::runtime::GpuPassTimes {
        scene_ns: slots[0],
        layer_ns: slots[1],
        chain_ns: slots[2],
        composite_ns: slots[3],
        restore_ns: slots[4],
        backdrop_ns: slots[5],
        overlay_ns: slots[6],
        blit_ns: slots[7],
    }
}

/// The frame's query state and the one-frame-late readback.
pub(crate) struct GpuTiming {
    query_set: Option<wgpu::QuerySet>,
    /// Where `resolve_query_set` writes: one buffer per parity so a resolve never lands on the
    /// buffer being mapped.
    resolved: [Option<wgpu::Buffer>; 2],
    /// `MAP_READ` copies of the resolved buffers, because a buffer cannot be both a query
    /// destination and mappable.
    readable: [Option<wgpu::Buffer>; 2],
    /// Whether a map is posted and not yet consumed, per slot. `ready` says its callback ran.
    ///
    /// Two flags because a posted map that never completes is not the same as one that did: the
    /// first must not be posted again, and the second must be read and unmapped.
    requested: [Cell<bool>; 2],
    ready: [Arc<AtomicBool>; 2],
    /// Parity of the frame currently being encoded, and of the one awaiting a map.
    parity: Cell<usize>,
    in_flight: Cell<Option<u64>>,
    /// The frame being encoded now, so a span can say which frame it belongs to.
    current_frame: Cell<u64>,
    /// Nanoseconds per timestamp tick, as the queue reports it.
    period_ns: f32,
    /// Marks claimed this frame, in query order.
    marks: RefCell<Vec<GpuPhase>>,
    /// Marks of the frame whose queries are in flight. Separate from `marks` because the read
    /// happens while the next frame's passes are already claiming their own.
    in_flight_marks: RefCell<Vec<GpuPhase>>,
    /// The last frame whose timestamps could be read, and its index.
    last: RefCell<Option<(u64, riode_core::runtime::GpuPassTimes)>>,
    enabled: bool,
}

impl GpuTiming {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        features: wgpu::Features,
        enabled: bool,
    ) -> Self {
        let on = enabled && features.contains(wgpu::Features::TIMESTAMP_QUERY);
        let mut timing = Self {
            query_set: None,
            resolved: [None, None],
            readable: [None, None],
            requested: [Cell::new(false), Cell::new(false)],
            ready: [Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false))],
            parity: Cell::new(0),
            in_flight: Cell::new(None),
            current_frame: Cell::new(0),
            period_ns: queue.get_timestamp_period(),
            marks: RefCell::new(Vec::with_capacity(MAX_MARKS as usize)),
            in_flight_marks: RefCell::new(Vec::new()),
            last: RefCell::new(None),
            enabled: on,
        };
        if !on {
            return timing;
        }
        timing.query_set = Some(device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("riode-gpu-time"),
            ty: wgpu::QueryType::Timestamp,
            count: MAX_MARKS * 2,
        }));
        let resolved_bytes = u64::from(MAX_MARKS) * 2 * TIMESTAMP_SIZE;
        let readable_bytes = u64::from(MAX_MARKS) * 2 * TIMESTAMP_SIZE;
        for slot in 0..2 {
            timing.resolved[slot] = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("riode-gpu-time-resolved"),
                size: resolved_bytes,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }));
            timing.readable[slot] = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("riode-gpu-time-readable"),
                size: readable_bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        timing
    }

    /// Whether this process can measure GPU time at all.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    /// The last frame whose spans were read, and theirs.
    pub(crate) fn last(&self) -> Option<(u64, riode_core::runtime::GpuPassTimes)> {
        *self.last.borrow()
    }

    /// Claims the next pair of queries for one pass. `None` when unsupported or out of slots — and
    /// `None` is what a `RenderPassDescriptor` wants anyway, so the call sites read the same either
    /// way.
    pub(crate) fn marks(&self, phase: GpuPhase) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let query_set = self.query_set.as_ref()?;
        let index = counts::fitted(self.marks.borrow().len());
        if index >= MAX_MARKS {
            return None;
        }
        self.marks.borrow_mut().push(phase);
        let first = Some(index * 2);
        Some(wgpu::RenderPassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: first,
            end_of_pass_write_index: first.map(|first| first + 1),
        })
    }

    /// Starts the next frame: stamps it, claims no marks, and publishes whatever the previous frame
    /// left in flight. Called before any pass is encoded, so a frame never mixes two frames'
    /// queries, and the counter lives here because this is its only reader.
    pub(crate) fn begin(&self, device: &wgpu::Device) {
        let frame = self.current_frame.get() + 1;
        self.current_frame.set(frame);
        self.marks.borrow_mut().clear();
        if !self.enabled {
            return;
        }
        if self.in_flight.get().is_some() {
            let slot = 1 - self.parity.get();
            if let Some(buffer) = self.readable[slot].as_ref() {
                if !self.requested[slot].get() {
                    let flag = Arc::clone(&self.ready[slot]);
                    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                        if result.is_ok() {
                            flag.store(true, Ordering::Release);
                        }
                    });
                    self.requested[slot].set(true);
                }
            }
        }
        // Non-blocking: this only invokes callbacks that are already satisfiable. A poll that waits
        // is the stall this whole module exists to avoid.
        drop(device.poll(wgpu::PollType::Poll));
        self.collect();
    }

    /// Resolves this frame's pairs and copies them where they can be mapped. Called after every
    /// pass has ended and before the submission that contains them.
    pub(crate) fn end_frame(&self, encoder: &mut wgpu::CommandEncoder) {
        if !self.enabled {
            return;
        }
        let marks = counts::fitted(self.marks.borrow().len());
        if marks == 0 {
            return;
        }
        let slot = self.parity.get();
        // A slot can still hold a map that never completed. The read is opportunistic, but a copy
        // into a mapped buffer is a validation error, so the spans are given up, not the frame.
        self.release(slot);
        let (Some(query_set), Some(resolved), Some(readable)) = (
            self.query_set.as_ref(),
            self.resolved[slot].as_ref(),
            self.readable[slot].as_ref(),
        ) else {
            return;
        };
        let pairs = marks * 2;
        encoder.resolve_query_set(query_set, 0..pairs, resolved, 0);
        encoder.copy_buffer_to_buffer(
            resolved,
            0,
            readable,
            0,
            u64::from(pairs) * TIMESTAMP_SIZE,
        );
        *self.in_flight_marks.borrow_mut() = self.marks.borrow().clone();
        self.in_flight.set(Some(self.current_frame.get()));
        self.parity.set(1 - slot);
    }

    /// Drops any outstanding map on `slot`, so the slot can be written again.
    fn release(&self, slot: usize) {
        if !self.requested[slot].replace(false) {
            return;
        }
        self.ready[slot].store(false, Ordering::Release);
        if let Some(buffer) = self.readable[slot].as_ref() {
            buffer.unmap();
        }
    }

    /// Reads the previous frame's spans, if the GPU has finished with them.
    ///
    /// Returns the frame they belong to and the per-phase sums. `None` while the map is still
    /// pending, which is the normal case for the frame right after a busy one.
    pub(crate) fn collect(&self) -> Option<(u64, riode_core::runtime::GpuPassTimes)> {
        let frame = self.in_flight.get()?;
        if !self.enabled {
            return None;
        }
        let slot = 1 - self.parity.get();
        if !self.requested[slot].get() || !self.ready[slot].load(Ordering::Acquire) {
            return None;
        }
        let buffer = self.readable[slot].as_ref()?;
        let periods = {
            let view = buffer.get_mapped_range(..).ok()?;
            let (ticks, _) = view.as_chunks::<TIMESTAMP_WORDS>();
            ticks
                .iter()
                .map(|tick| u64::from_le_bytes(*tick))
                .collect::<Vec<u64>>()
        };
        buffer.unmap();
        self.requested[slot].set(false);
        self.ready[slot].store(false, Ordering::Release);
        let marks = self.in_flight_marks.borrow().clone();
        let mut slots: [Option<u64>; 8] = [None; 8];
        for (index, phase) in marks.iter().enumerate() {
            let (Some(begin), Some(end)) = (
                periods.get(index * 2).copied(),
                periods.get(index * 2 + 1).copied(),
            ) else {
                continue;
            };
            // A backend may return an unusable pair (a dropped pass, or a timestamp that never
            // landed). Skip it rather than report a negative or absurd span.
            if end < begin {
                continue;
            }
            let span = counts::span((end - begin) as f64 * f64::from(self.period_ns));
            let slot = &mut slots[phase.index()];
            *slot = Some(slot.unwrap_or(0) + span);
        }
        self.in_flight.set(None);
        let times = from_slots(slots);
        *self.last.borrow_mut() = Some((frame, times));
        Some((frame, times))
    }
}
