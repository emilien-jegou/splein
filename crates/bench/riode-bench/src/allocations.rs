// Responsibility: Counts the process's allocations, so a frame's allocation rate is a number a run can report.

//! Why a second allocation instrument when `memory.rs` already reads `smaps_rollup`: that one samples
//! *bytes resident*, once every `RSS_SAMPLE_INTERVAL_FRAMES`, and a page that allocates a great deal
//! and drops it all before the sample reads as flat. `roadmap/perf-work.md`'s structural-sharing item
//! asks a different question — how many allocations a frame makes, and how many bytes it asks the
//! allocator for — and only a counter in the allocator can answer it.
//!
//! Installed as this crate's global allocator, which every workload links. Two relaxed atomic
//! increments per allocation is the whole cost; counting only some workloads would have made their
//! allocation rates incomparable with every other workload's.
//!
//! What it is not: attribution. It counts the process, including the recorder's own per-frame write
//! and whatever the driver allocates on this thread. Read it as "this frame's allocations", the same
//! caveat the PMU counters carry.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static ALLOCATED_BYTES: AtomicU64 = AtomicU64::new(0);

/// The system allocator, with a counter in front of it.
///
/// No bookkeeping beyond two counters, so it cannot recurse into itself, and no lock: an allocator
/// that took one would change the thing it measures.
pub struct CountingAllocator;

// SAFETY: every method forwards to `System` unchanged, which is the allocator this would otherwise
// use. The counters are relaxed atomics touching no allocation state.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: the caller's contract, forwarded verbatim.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, forwarded verbatim.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: the caller's contract, forwarded verbatim.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        let grown = new_size.saturating_sub(layout.size()) as u64;
        ALLOCATED_BYTES.fetch_add(grown, Ordering::Relaxed);
        // SAFETY: the caller's contract, forwarded verbatim.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// Allocations and allocated bytes since the process started.
///
/// Cumulative, not per frame: the frame is a difference of two reads, which is how a counter that
/// cannot see frames is read rather than an instrument that resets itself on a boundary it does not
/// know about.
#[must_use]
pub fn totals() -> (u64, u64) {
    (
        ALLOCATIONS.load(Ordering::Relaxed),
        ALLOCATED_BYTES.load(Ordering::Relaxed),
    )
}
