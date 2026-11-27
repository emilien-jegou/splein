// Responsibility: The shape container: the passes that define a node's clip geometry.

#![allow(clippy::arc_with_non_send_sync)] // Immutable chains are shared but evaluated on the UI thread.

use crate::foundation::Geo;
use crate::foundation::Pass;
use std::fmt;
use std::sync::Arc;

/// The subset of a paint bundle that defines geometry rather than colour: corner radii, the
/// SDF every other phase reads, and the clip they are confined to.
///
/// It holds [`Pass`] entries like every other phase; what makes it a different field is that
/// its `resolve_geo` output is the input of all the others.
#[derive(Clone)]
pub struct ShapeContainer {
    pub passes: Arc<Vec<Box<dyn Pass>>>,
}

impl ShapeContainer {
    pub fn empty() -> Self {
        Self {
            passes: Arc::new(Vec::new()),
        }
    }

    pub fn new<P: Pass>(pass: P) -> Self {
        Self {
            passes: Arc::new(vec![Box::new(pass)]),
        }
    }

    pub fn collect<I, P>(passes: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Pass,
    {
        Self {
            passes: Arc::new(
                passes
                    .into_iter()
                    .map(|p| Box::new(p) as Box<dyn Pass>)
                    .collect(),
            ),
        }
    }

    pub fn from_boxes(passes: Vec<Box<dyn Pass>>) -> Self {
        Self {
            passes: Arc::new(passes),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }

    pub fn passes(&self) -> &[Box<dyn Pass>] {
        &self.passes
    }

    pub fn resolve_geo(&self, geo: &mut Geo) {
        for pass in self.passes() {
            pass.resolve_geo(geo);
        }
    }
}

impl Default for ShapeContainer {
    fn default() -> Self {
        Self::empty()
    }
}

impl<P: Pass> From<P> for ShapeContainer {
    fn from(pass: P) -> Self {
        Self::new(pass)
    }
}

impl<P: Pass, const N: usize> From<[P; N]> for ShapeContainer {
    fn from(passes: [P; N]) -> Self {
        Self::collect(passes)
    }
}

impl From<Vec<Box<dyn Pass>>> for ShapeContainer {
    fn from(passes: Vec<Box<dyn Pass>>) -> Self {
        Self::from_boxes(passes)
    }
}

impl PartialEq for ShapeContainer {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.passes, &other.passes)
    }
}

impl fmt::Debug for ShapeContainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shape")
            .field("passes", &self.passes.len())
            .finish()
    }
}
