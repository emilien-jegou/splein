// Single responsibility: Intersecting scissor-rect clip stack.

use riode::foundation::ResolvedRect;

/// Intersecting square-clip stack. Rounded clips are approximated by their
/// bounding box here; true rounded masking lands with the SDF pipeline.
#[derive(Default)]
pub struct ClipStack {
    stack: Vec<ResolvedRect>,
}

impl ClipStack {
    pub fn reset(&mut self) {
        self.stack.clear();
    }

    pub fn push(&mut self, rect: &ResolvedRect) {
        let next = match self.stack.last() {
            Some(top) => top.intersect(rect),
            None => *rect,
        };
        self.stack.push(next);
    }

    pub fn pop(&mut self) {
        self.stack.pop();
    }

    /// TEMP diagnostic (clip-escape hunt; remove after fix): current depth.
    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn current(&self) -> Option<ResolvedRect> {
        self.stack.last().copied()
    }
}
