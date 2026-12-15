//! Public facade for Riode benchmark recording and persistence.

pub mod allocations;
#[cfg(target_os = "linux")]
mod counters;
#[cfg(target_os = "linux")]
mod memory;
mod harness;
mod provenance;
mod recorder;
#[allow(dead_code)]
#[path = "stats.rs"]
mod stats;
mod store;

/// The global allocator every workload that links this crate counts with: see [`allocations`].
#[global_allocator]
static RIODE_BENCH_ALLOCATOR: allocations::CountingAllocator = allocations::CountingAllocator;

pub use harness::*;
pub use provenance::recorded_run_metadata;
pub use recorder::*;
pub use store::BenchStore;
