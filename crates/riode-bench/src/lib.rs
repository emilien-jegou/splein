//! Public facade for Riode benchmark recording and persistence.

mod recorder;
#[allow(dead_code)]
#[path = "stats.rs"]
mod stats;
mod store;

pub use recorder::*;
pub use store::BenchStore;
