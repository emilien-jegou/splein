// Responsibility: The backend registry — which `Transport` implementations exist.

#[cfg(feature = "ureq")]
pub mod ureq;

#[cfg(feature = "ureq")]
pub use self::ureq::UreqBackend;
