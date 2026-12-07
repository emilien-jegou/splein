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
        "nodes={} passes={} transient_bytes={} peak_bytes={} groups={:?} levels={built}/{read} cse={cse} packed={packed}",
        census.nodes,
        census.passes,
        census.bytes,
        census.peak_bytes,
        census.groups,
        built = census.levels_built,
        read = census.levels_read,
        cse = census.cse,
        packed = census.packed_bytes,
    );
    for (index, node) in plan.nodes().iter().enumerate() {
        let reads: Vec<String> = node
            .reads
            .iter()
            .map(|read| {
                // The level a filtered read names, when it names one: the whole point of recording
                // it is that a level nobody names is a pass the frame did not need.
                format!(
                    "r{}v{}{}",
                    plan.spec(read.resource).role as u8,
                    read.version.0,
                    read.lod
                        .map_or(String::new(), |lod| format!("@{lod:.2}"))
                )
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
            texel::offset(node.region.width, Rounding::Nearest),
            texel::offset(node.region.height, Rounding::Nearest),
            texel::pixel(node.region.x, Rounding::Nearest),
            texel::pixel(node.region.y, Rounding::Nearest),
        ));
    }
    out
}
