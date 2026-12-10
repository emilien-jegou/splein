// Responsibility: Rebuilds one glyph atlas page, dropping stale cells.

use super::*;

impl AtlasPage {
    /// Drops stale cells and re-uploads survivors into a fresh shelf, issued as
    /// one whole-page upload. Returns the slot keys that were dropped.
    pub(crate) fn repack(&mut self, queue: &wgpu::Queue, frame: u64) -> Vec<(u64, u8, u16)> {
        self.flush(queue);
        type LiveCell = ((u64, u8, u16), Vec<u8>, (i32, i32, u32, u32));
        let live: Vec<LiveCell> = self
            .map
            .iter()
            .filter(|(_, cell)| frame.saturating_sub(cell.last_used) < STALE_FRAMES)
            .map(|(slot, cell)| {
                // Bearings move with the cell: they describe where the bitmap sits relative to the
                // pen, which a repack changes the atlas position of and not the glyph's.
                let entry = cell.entry;
                (
                    *slot,
                    cell.data.clone(),
                    (entry.left, entry.top, entry.w, entry.h),
                )
            })
            .collect();
        let mut dropped: Vec<(u64, u8, u16)> = self
            .map
            .keys()
            .filter(|slot| !live.iter().any(|(key, _, _)| key == *slot))
            .copied()
            .collect();
        dropped.sort_unstable();
        self.map.clear();
        self.cursor = Cursor {
            x: 0,
            y: 0,
            row_h: 0,
        };

        // 2048x2048 R8 image is exactly 4MB; row pitch 2048 is 256-aligned.
        self.staging.clear();
        self.staging.resize((ATLAS_SIZE * ATLAS_SIZE) as usize, 0);

        for (slot, data, (left, top, w, h)) in live {
            let Some((x, y, cursor)) = self.probe(w, h) else {
                dropped.push(slot);
                continue;
            };
            self.cursor = cursor;
            let guttered = gutter(w, h, &data);
            let (cw, ch) = (w + 2 * GUTTER, h + 2 * GUTTER);
            for row in 0..ch {
                let src = (row * cw) as usize;
                let dst = ((y + row) * ATLAS_SIZE + x) as usize;
                self.staging[dst..dst + cw as usize]
                    .copy_from_slice(&guttered[src..src + cw as usize]);
            }
            self.map.insert(
                slot,
                Cell {
                    entry: entry_for(
                        CellRect {
                            page: self.index,
                            x,
                            y,
                            w,
                            h,
                        },
                        (left, top),
                    ),
                    data,
                    last_used: frame,
                },
            );
        }

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.staging,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );

        tracing::debug!(
            page = self.index,
            dropped = dropped.len(),
            live = self.map.len(),
            "atlas page repack"
        );
        dropped
    }
}
