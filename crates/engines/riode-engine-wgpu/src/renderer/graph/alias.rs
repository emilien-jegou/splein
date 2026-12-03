// Responsibility: The alias measurement: what the frame's transients cost once they pack.

use super::*;

impl FramePlan {
    /// The transient memory an aliasing allocator would have needed for this frame.
    ///
    /// Every transient lives from the node that first touches it to the last one that does, so
    /// two allocations whose spans never overlap could share one texture — if they are the same
    /// size class, which is the shape the pooled captures already use: each edge rounded up to
    /// `CAPTURE_CLASS` texels, the pool keyed on the class. This walks the spans in touch order
    /// and hands each allocation the first free bin of its class; the bins' sizes, summed, are
    /// the packed total. `Census::bytes - packed_bytes` is the number aliasing could give back.
    ///
    /// A measurement, like `peak_live_bytes` beside it: the allocator itself is the pooled
    /// slots' work, and the model here is what that work has to beat. Targets stay out, exactly
    /// as `bytes` leaves them out — the surface and a layer's content are what the frame draws.
    pub(crate) fn packed_bytes(&self) -> u64 {
        let mut spans: Vec<(ResourceId, usize, usize)> = Vec::new();
        let mut touch = |resource: ResourceId, at: usize| match spans
            .iter_mut()
            .find(|span| span.0 == resource)
        {
            Some(span) => span.2 = span.2.max(at),
            None => spans.push((resource, at, at)),
        };
        for (at, node) in self.nodes().iter().enumerate() {
            for write in &node.writes {
                touch(write.resource, at);
            }
            for read in &node.reads {
                touch(read.resource, at);
            }
        }
        spans.retain(|span| self.spec(span.0).role != Role::Target);
        spans.sort_by_key(|span| (span.1, span.2));
        // One bin per class in use: `last` is the span end of whatever most recently used it.
        let mut bins: Vec<(ResourceSpec, usize)> = Vec::new();
        for (resource, start, end) in spans {
            let class = class_of(self.spec(resource));
            match bins.iter_mut().find(|entry| entry.0 == class && entry.1 < start) {
                Some(entry) => entry.1 = entry.1.max(end),
                None => bins.push((class, end)),
            }
        }
        bins.iter().map(|(class, _)| class.bytes()).sum()
    }
}

/// The size class an allocation is served in: each edge up to a `CAPTURE_CLASS` multiple, the
/// class — not the allocation — being what the pool keys on and what two aliases must share.
fn class_of(spec: &ResourceSpec) -> ResourceSpec {
    let round = |edge: u32| edge.div_ceil(CAPTURE_CLASS).max(1) * CAPTURE_CLASS;
    ResourceSpec {
        width: round(spec.width),
        height: round(spec.height),
        ..*spec
    }
}
