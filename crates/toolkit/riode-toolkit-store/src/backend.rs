// Responsibility: The backend contract — one acknowledged put per key.

use std::io;

pub mod files;
#[cfg(feature = "fjall")]
pub mod fjall;

/// A scope's durable key/value storage.
///
/// House assumption: one backend per scope per process. The trait takes
/// `&mut self` so a backend that needs internal locking can add it, but the
/// coalescer in [`crate::write`] never shares one across threads and never
/// assumes an implementation is locked.
pub trait Backend {
    /// Durably store `bytes` under `key`. Returning `Ok` is the acknowledgement
    /// the write-behind queue counts on: `Ok` means the value survives a crash.
    fn put(&mut self, key: &str, bytes: &[u8]) -> io::Result<()>;

    /// The bytes stored under `key`, if any.
    fn get(&self, key: &str) -> io::Result<Option<Vec<u8>>>;

    /// Drop `key` from the store; `true` when it was present.
    fn remove(&mut self, key: &str) -> bool;

    /// Every key the store currently holds.
    fn keys(&self) -> Vec<String>;
}
