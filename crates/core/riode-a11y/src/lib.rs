// Responsibility: Crate root declaring the accessibility bridge's module boundaries.

pub mod bridge;
pub mod extension;
pub mod tree;

#[cfg(test)]
mod tree_tests;

pub use extension::AccessibilityExtension;
pub use tree::{AccessibleNode, AccessibilityTree, sample_tree};
