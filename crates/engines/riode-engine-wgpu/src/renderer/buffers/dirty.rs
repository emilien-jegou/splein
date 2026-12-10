// Responsibility: The one diffing writer — a byte span reaches the GPU only when the buffer does
// not already hold it.

/// Block size the diff compares in. Four-byte diffs thrashed the cache on large vertex buffers; a
/// 16-byte block still satisfies the copy alignment and cuts the comparison loop fourfold.
const BLOCK: usize = 16;

/// Equal gaps this small are worth crossing in one write rather than two calls.
const COALESCE_GAP: usize = 64;

/// The spans of `bytes` that differ from `previous`, as half-open byte ranges.
///
/// `previous` is what the GPU buffer holds for that prefix, so an empty result means the caller
/// can skip the write entirely — the rule this whole module exists for. A prefix longer than
/// `previous` counts as changed: nothing is known to be under it.
pub(crate) fn changed_spans(previous: &[u8], bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let next = (offset + BLOCK).min(bytes.len());
        let same = previous
            .get(offset..next)
            .is_some_and(|before| before == &bytes[offset..next]);
        if !same {
            match spans.last_mut() {
                Some((_, end)) if offset.saturating_sub(*end) <= COALESCE_GAP => *end = next,
                _ => spans.push((offset, next)),
            }
        }
        offset = next;
    }
    spans
}

/// Whether this write is a no-op in both directions: nothing for the GPU, and nothing for the
/// mirror either.
///
/// The two conditions are separate facts and both are needed. Every block matches, so there is
/// nothing to upload. And the mirror has the same length, so what `write_dirty` would copy back
/// into it is the bytes it already holds — a full memcpy per unchanged buffer per frame, which is
/// what an idle frame used to pay for every vertex buffer it re-staged.
///
/// Length is not a formality: `changed_spans` iterates over the *new* bytes, so a mirror longer than
/// them reports no spans while still holding a stale tail. That case must fall through to the copy.
fn nothing_to_write(uploaded: &[u8], bytes: &[u8]) -> bool {
    uploaded.len() == bytes.len() && changed_spans(uploaded, bytes).is_empty()
}

/// Writes the spans of `bytes` the buffer does not already hold, and updates the mirror of what it
/// holds now. Returns the number of bytes actually written.
///
/// `force_full` is for a buffer the caller has just recreated: nothing of it survives, so the diff
/// would be a lie.
pub(crate) fn write_dirty(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    uploaded: &mut Vec<u8>,
    bytes: &[u8],
    force_full: bool,
) -> usize {
    if !force_full && nothing_to_write(uploaded, bytes) {
        // Not one byte differs, so the mirror already *is* the new bytes: returning here is what
        // turns an unchanged buffer from "diff + memcpy" into "diff".
        return 0;
    }
    let written = if force_full || uploaded.is_empty() {
        queue.write_buffer(buffer, 0, bytes);
        bytes.len()
    } else {
        let mut written = 0;
        for (start, end) in changed_spans(uploaded, bytes) {
            queue.write_buffer(buffer, start as u64, &bytes[start..end]);
            written += end - start;
        }
        written
    };
    uploaded.clear();
    uploaded.extend_from_slice(bytes);
    written
}

/// Writes `bytes` as one call, unless the buffer already holds exactly them. Returns the bytes
/// written.
///
/// This is the span diff's coarser sibling, for the uniform rings: a ring is re-staged from offset
/// zero every frame with slots a quarter of a kilobyte apart, so diffing it would turn one write
/// into one call per slot — measured 2026-12-14, that was 230 us a frame against 65 for the single
/// write it replaced. A ring that did not change at all is skipped, which is the case worth
/// catching.
pub(crate) fn write_prefix(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    uploaded: &mut Vec<u8>,
    bytes: &[u8],
) -> usize {
    if uploaded == bytes {
        return 0;
    }
    queue.write_buffer(buffer, 0, bytes);
    uploaded.clear();
    uploaded.extend_from_slice(bytes);
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::{changed_spans, nothing_to_write};

    #[test]
    fn identical_bytes_are_no_spans_at_all() {
        let bytes: Vec<u8> = (0..256).map(|i| i as u8).collect();
        assert!(changed_spans(&bytes, &bytes).is_empty(), "a rewrite of what is already there");
    }

    #[test]
    fn one_changed_block_is_one_span() {
        let mut bytes = vec![0u8; 128];
        let previous = bytes.clone();
        bytes[32] = 1;
        assert_eq!(changed_spans(&previous, &bytes), vec![(32, 48)]);
    }

    #[test]
    fn nearby_changes_share_one_write() {
        let mut bytes = vec![0u8; 128];
        let previous = bytes.clone();
        bytes[16] = 1;
        bytes[48] = 1;
        assert_eq!(
            changed_spans(&previous, &bytes),
            vec![(16, 64)],
            "a 0-byte gap between two changed blocks is not worth a second call"
        );
    }

    #[test]
    fn distant_changes_stay_separate() {
        let mut bytes = vec![0u8; 512];
        let previous = bytes.clone();
        bytes[0] = 1;
        bytes[400] = 1;
        assert_eq!(changed_spans(&previous, &bytes), vec![(0, 16), (400, 416)]);
    }

    #[test]
    fn a_longer_prefix_counts_as_changed() {
        let previous = vec![0u8; 32];
        let bytes = vec![0u8; 128];
        assert_eq!(changed_spans(&previous, &bytes), vec![(32, 128)]);
    }

    #[test]
    fn a_shorter_prefix_compares_what_it_can() {
        let previous = vec![0u8; 128];
        let bytes = vec![0u8; 32];
        assert!(changed_spans(&previous, &bytes).is_empty());
    }

    /// The skip an idle frame takes: same bytes, so nothing is uploaded *and* nothing is copied into
    /// the mirror.
    #[test]
    fn identical_bytes_are_nothing_to_write() {
        let bytes: Vec<u8> = (0..1024).map(|i| i as u8).collect();
        assert!(
            nothing_to_write(&bytes, &bytes),
            "an unchanged buffer costs one diff and no copy"
        );
    }

    /// The case the length check exists for: `changed_spans` over a shorter `bytes` finds nothing to
    /// change, but the mirror still holds a tail the buffer does not, so the copy has to happen.
    #[test]
    fn a_shorter_write_still_refreshes_the_mirror() {
        let previous = vec![7u8; 128];
        let bytes = vec![7u8; 32];
        assert!(changed_spans(&previous, &bytes).is_empty());
        assert!(
            !nothing_to_write(&previous, &bytes),
            "a stale tail is not a no-op"
        );
    }

    /// One changed block is enough to fall through to the diff-and-copy path.
    #[test]
    fn one_changed_block_is_something_to_write() {
        let bytes = vec![0u8; 128];
        let mut next = bytes.clone();
        next[64] = 1;
        assert!(!nothing_to_write(&bytes, &next));
    }
}
