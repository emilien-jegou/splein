// Responsibility: Renders a plan as the one line a frame trace keeps.

use super::*;

/// The plan as text, one node per line, for `RIODE_TRACE_FRAME` output.
///
/// Deliberately compact and stable: it is written on every traced frame, and comparing two of them
/// is how a change in scheduling is noticed. Nodes are draws, passes are authored work, bytes are
/// the transient resources the plan declared.
pub(crate) fn dump(plan: &FramePlan) -> String {
    let census = plan.census();
    let mut out = format!(
        "nodes={} passes={} transient_bytes={} groups={:?}",
        census.nodes, census.passes, census.bytes, census.groups
    );
    for (index, node) in plan.nodes().iter().enumerate() {
        let reads: Vec<String> = node
            .reads
            .iter()
            .map(|read| {
                format!("r{}v{}", plan.spec(read.resource).role as u8, read.version.0)
            })
            .collect();
        let writes: Vec<String> = node
            .writes
            .iter()
            .map(|write| {
                format!("r{}v{}", plan.spec(write.resource).role as u8, write.version.0)
            })
            .collect();
        out.push_str(&format!(
            " | n{index} {:?} p{} [{}]->[{}] {}x{}+{},{}",
            node.kind,
            node.passes,
            reads.join(" "),
            writes.join(" "),
            node.region.width as u32,
            node.region.height as u32,
            node.region.x as i32,
            node.region.y as i32,
        ));
    }
    out
}
