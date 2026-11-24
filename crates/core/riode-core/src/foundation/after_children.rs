// Single responsibility: Draw-stage chain painted after a node's children.

#![allow(clippy::arc_with_non_send_sync)] // Immutable pipelines are shared but evaluated on the UI thread.

use crate::foundation::material::{Material, Stage};
use std::fmt;
use std::sync::Arc;

#[derive(Clone)]
pub struct AfterChildren {
    pub stages: Arc<Vec<Arc<dyn Stage>>>,
}

impl AfterChildren {
    pub fn empty() -> Self {
        Self {
            stages: Arc::new(Vec::new()),
        }
    }

    pub fn collect<I, S>(stages: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Stage,
    {
        Self {
            stages: Arc::new(
                stages
                    .into_iter()
                    .map(|s| Arc::new(s) as Arc<dyn Stage>)
                    .collect(),
            ),
        }
    }

    pub fn from_boxes(stages: Vec<Box<dyn Stage>>) -> Self {
        Self {
            stages: Arc::new(stages.into_iter().map(Arc::from).collect()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }

    pub fn stages(&self) -> &[Arc<dyn Stage>] {
        &self.stages
    }

    /// Returns a new overlay chain with one additional stage while sharing
    /// its existing immutable stages.
    pub fn with_stage<S: Stage>(&self, stage: S) -> Self {
        let mut stages = self.stages.as_ref().clone();
        stages.push(Arc::new(stage));
        Self {
            stages: Arc::new(stages),
        }
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.stages, &other.stages)
    }

    pub fn to_material(&self) -> Material {
        Material {
            stages: Arc::clone(&self.stages),
        }
    }
}

impl PartialEq for AfterChildren {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.stages, &other.stages)
    }
}

impl fmt::Debug for AfterChildren {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AfterChildren")
            .field("stages", &self.stages.len())
            .finish()
    }
}

impl Default for AfterChildren {
    fn default() -> Self {
        Self::empty()
    }
}

impl<S: Stage> From<S> for AfterChildren {
    fn from(stage: S) -> Self {
        Self::collect([stage])
    }
}

impl<T: Stage, const N: usize> From<[T; N]> for AfterChildren {
    fn from(stages: [T; N]) -> Self {
        Self {
            stages: Arc::new(
                stages
                    .into_iter()
                    .map(|s| Arc::new(s) as Arc<dyn Stage>)
                    .collect(),
            ),
        }
    }
}

impl<T: Stage> From<Vec<T>> for AfterChildren {
    fn from(stages: Vec<T>) -> Self {
        Self {
            stages: Arc::new(
                stages
                    .into_iter()
                    .map(|s| Arc::new(s) as Arc<dyn Stage>)
                    .collect(),
            ),
        }
    }
}

impl From<Vec<Box<dyn Stage>>> for AfterChildren {
    fn from(stages: Vec<Box<dyn Stage>>) -> Self {
        Self::from_boxes(stages)
    }
}

impl From<Box<dyn Stage>> for AfterChildren {
    fn from(stage: Box<dyn Stage>) -> Self {
        Self::from_boxes(vec![stage])
    }
}
