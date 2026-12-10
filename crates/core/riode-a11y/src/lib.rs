// Responsibility: Crate root declaring the accessibility bridge's module boundaries.

pub mod bridge;
pub mod extension;
#[cfg(feature = "atspi")]
pub mod host;
#[cfg(feature = "atspi")]
pub mod socket;
pub mod tree;

#[cfg(test)]
mod tree_tests;

#[cfg(all(test, feature = "atspi"))]
#[path = "socket_tests.rs"]
mod socket_tests;

pub use extension::AccessibilityExtension;
#[cfg(feature = "atspi")]
pub use host::{atspi_host, AtspiHost, Inbox};
#[cfg(feature = "atspi")]
pub use socket::{AtspiSocket, Item};
pub use tree::{AccessibleNode, AccessibilityTree, sample_tree};
