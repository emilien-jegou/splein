//! Public facade for Riode benchmark recording and persistence.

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

pub use harness::*;
pub use provenance::recorded_run_metadata;
pub use recorder::*;
pub use store::BenchStore;
