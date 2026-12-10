// Responsibility: The overlay pass — what an extension's chunk changed, and the damage that implies.

use super::Scene;
use super::super::chunk::{ChunkTag, SceneChunk};
use super::super::command::hash_commands;

/// What one producer's overlay looked like: enough to tell an unchanged overlay from a moved or
/// edited one without keeping its command stream alive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OverlayDrawn {
    tag: ChunkTag,
    hash: u64,
    bounds: crate::foundation::ResolvedRect,
}

impl Scene {
    /// Opens an overlay pass: forgets last frame's damage and drops last frame's overlay chunks.
    ///
    /// The drop is by tag, not by index — the compile pass may have emitted a different number of
    /// chunks than last frame, so an index would keep or discard the wrong ones.
    pub fn begin_overlays(&mut self) {
        self.overlay_damage.clear();
        self.retain_tree();
    }

    /// Closes an overlay pass: a producer that drew last frame and not this one has been erased, so
    /// the pixels its box covered need repainting by whatever is underneath.
    pub fn end_overlays(&mut self) {
        for drawn in std::mem::take(&mut self.overlay_prev) {
            self.overlay_damage.push(drawn.bounds);
        }
    }

    /// Regions the overlays made dirty this frame, in record order.
    pub fn overlay_damage(&self) -> &[crate::foundation::ResolvedRect] {
        &self.overlay_damage
    }

    /// Appends an extension's overlay chunk, tagged with its producer.
    ///
    /// Damage is banked only when this producer's output changed: same content at the same bounds
    /// as last frame banks nothing (the pixels are already correct), a move or an edit banks both
    /// the rect it left and the rect it now covers.
    pub fn push_overlay(&mut self, producer: u32, mut chunk: SceneChunk) {
        if chunk.is_empty() {
            return;
        }
        chunk.tag = ChunkTag::Overlay(producer);
        if chunk.content_hash.is_none() {
            chunk.content_hash = Some(hash_commands(&chunk.commands));
        }
        let drawn = OverlayDrawn {
            tag: chunk.tag,
            hash: chunk.content_hash.unwrap_or_default(),
            bounds: chunk.bounds,
        };
        let previous = self
            .overlay_prev
            .iter()
            .position(|entry| entry.tag == drawn.tag)
            .map(|index| self.overlay_prev.swap_remove(index));
        match previous {
            Some(previous) => {
                // Either half can change the pixels: new content at the same box, or the same
                // content somewhere else. Both leave the old rect to repaint.
                if previous.hash != drawn.hash || previous.bounds != drawn.bounds {
                    self.overlay_damage.push(previous.bounds);
                    self.overlay_damage.push(drawn.bounds);
                }
            }
            None => self.overlay_damage.push(drawn.bounds),
        }
        self.push_chunk(chunk);
    }

    /// Removes every overlay chunk, remembering what each one drew so the next frame can tell an
    /// unchanged overlay from a changed one.
    pub(crate) fn retain_tree(&mut self) {
        let mut dropped: Vec<usize> = Vec::new();
        for (index, chunk) in self.chunks.iter().enumerate() {
            if !chunk.tag.is_tree() {
                dropped.push(index);
            }
        }
        for index in dropped.into_iter().rev() {
            let chunk = self.chunks.remove(index);
            self.overlay_prev.push(OverlayDrawn {
                tag: chunk.tag,
                hash: chunk.content_hash.unwrap_or_default(),
                bounds: chunk.bounds,
            });
            self.reclaim(chunk);
        }
    }
}
