// Responsibility: Proofs of the run index — same partitions as the linear scan, sub-quadratic cost.

use super::*;

/// What the planner asked per draw before the index existed: a scan of the whole run.
struct Naive {
    bounds: Vec<ResolvedRect>,
}

impl Naive {
    fn new() -> Self {
        Naive { bounds: Vec::new() }
    }

    fn overlaps(&self, bounds: ResolvedRect) -> bool {
        self.bounds.iter().any(|item| item.intersects(&bounds))
    }

    fn insert(&mut self, bounds: ResolvedRect) {
        self.bounds.push(bounds);
    }

    fn clear(&mut self) {
        self.bounds.clear();
    }
}

/// Feeds one rect sequence through both, with identical flush rules, and reports the run lengths.
fn partitions(rects: &[ResolvedRect]) -> (Vec<usize>, Vec<usize>) {
    let mut indexed = RunIndex::new();
    let mut naive = Naive::new();
    let (mut by_index, mut by_naive) = (Vec::new(), Vec::new());
    let (mut run_indexed, mut run_naive) = (0usize, 0usize);

    for bounds in rects {
        let index_says = indexed.overlaps(*bounds);
        let naive_says = naive.overlaps(*bounds);
        assert_eq!(
            index_says, naive_says,
            "the index and the scan disagree about {bounds:?}"
        );
        if index_says {
            indexed.clear();
            naive.clear();
            by_index.push(run_indexed);
            by_naive.push(run_naive);
            run_indexed = 0;
            run_naive = 0;
        }
        indexed.insert(*bounds);
        naive.insert(*bounds);
        run_indexed += 1;
        run_naive += 1;
    }
    by_index.push(run_indexed);
    by_naive.push(run_naive);
    (by_index, by_naive)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
    ResolvedRect::builder().x(x).y(y).width(w).height(h).build()
}

/// A deterministic pseudo-random scene: small boxes, big backdrops, negative coordinates, collapsed
/// boxes and deliberate overlaps. Every disagreement is caught where it happens, so this is a
/// differential test of the whole rule, not of a sampled case.
#[test]
fn the_index_partitions_exactly_like_the_linear_scan() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut rects = Vec::new();
    for i in 0..600 {
        let value = next();
        let x = (value % 900) as f32 - 100.0;
        let y = ((value >> 20) % 700) as f32 - 50.0;
        let shape = (value >> 40) % 10;
        rects.push(match shape {
            0 => rect(x, y, 0.0, 0.0),
            1 => rect(x, y, 600.0, 400.0),
            2 => rect(-1.0e7, y, 30.0, 30.0),
            3 => rect(x, y, 8.0, 512.0),
            _ => rect(x, y, 6.0 + (shape as f32) * 5.0, 6.0 + (shape as f32) * 4.0),
        });
        // Every fifth draw is a near-copy of the one before it: the overlap case a random scene is
        // unlikely to hit on its own.
        if i % 5 == 4 {
            let last = *rects.last().unwrap();
            rects.push(rect(last.x + 1.0, last.y + 1.0, last.width, last.height));
        }
    }

    let (by_index, by_naive) = partitions(&rects);
    assert_eq!(by_index, by_naive, "the partitions differ");
    assert!(
        by_index.iter().any(|len| *len > 8),
        "the scene kept a long run, so the cost claim below is about something"
    );
}

/// The cost shape the audit asked for: a long run of disjoint boxes. Before the index this was a
/// scan of every member per draw — n(n-1)/2 comparisons for the scene below. The index answers from
/// the tiles the newcomer touches, so the count stays linear in n.
#[test]
fn a_long_disjoint_run_costs_linear_comparisons() {
    const BOXES: usize = 4_000;
    // 20-pixel boxes on a 24-pixel pitch: disjoint, and dense enough that a tile holds several.
    let mut indexed = RunIndex::new();
    let mut linear = 0u64;
    for i in 0..BOXES {
        let x = (i % 100) as f32 * 24.0;
        let y = (i / 100) as f32 * 24.0;
        let bounds = rect(x, y, 20.0, 20.0);
        assert!(!indexed.overlaps(bounds), "the scene is disjoint by design");
        indexed.insert(bounds);
        linear += i as u64;
    }

    let probes = indexed.probes.get();
    assert!(
        probes <= BOXES as u64 * 16,
        "the index asked for {probes} bounds comparisons over {BOXES} boxes, which is not the \
         linear shape it exists for (the scan would have asked {linear})"
    );
}

/// A short run is answered by the scan, and the hand-over to tiles keeps every member it had.
///
/// The regression this pins: a page of boxes that each clip is a hundred runs of one or two members,
/// and tiling them paid a cell computation and two hash inserts per draw to narrow a candidate set of
/// two. The hand-over is where that could go wrong instead — the members filed while the run was
/// linear have to be filed again, or a long run would stop proving disjointness against its first
/// eight draws.
#[test]
fn a_short_run_is_answered_without_tiles_and_keeps_them_at_the_hand_over() {
    let mut indexed = RunIndex::new();
    for i in 0..LINEAR_RUN {
        let bounds = rect(i as f32 * 40.0, 0.0, 20.0, 20.0);
        assert!(!indexed.overlaps(bounds));
        indexed.insert(bounds);
    }
    assert!(!indexed.tiled, "eight members are a scan, not a tiling");

    // The draw that crosses the threshold files everything the run already held.
    let crossing = rect(LINEAR_RUN as f32 * 40.0, 0.0, 20.0, 20.0);
    assert!(!indexed.overlaps(crossing));
    indexed.insert(crossing);
    assert!(indexed.tiled);

    for member in 0..=LINEAR_RUN {
        let held = rect(member as f32 * 40.0, 0.0, 20.0, 20.0);
        assert!(
            indexed.overlaps(held),
            "member {member} was registered before the hand-over and has to still be found"
        );
    }
    indexed.clear();
    assert!(!indexed.tiled, "a flushed run starts linear again");
}
