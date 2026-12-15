// Responsibility: The proportionality probe's page — one fixed, heavy tree with a sweeping band of
// changed rows, and the kind of change selected by the scenario.

use riode::prelude::*;
use riode::paint::props::{fill, opacity};

/// Rows in the probe when the scenario does not scale it.
///
/// Deliberately heavy: a probe of *proportionality* only says something when the unchanged part of
/// the tree dwarfs the changed part, so that a pass over everything shows up as a number rather than
/// as noise. A light tree makes every kind of change look equally cheap, which is the one answer this
/// probe must be able to contradict.
pub(crate) const ROWS: usize = 30_000;
/// Rows the frame changes at once — a band that sweeps down the tree.
///
/// A band rather than one row because one changed node in five thousand is below what a counter can
/// resolve, and because a band is the shape real apps have: a hovered card takes its title, its ink
/// and its shadow with it, not one property on one node.
const BAND: usize = 32;
/// Row heights: the cold box, and the hot one the `size` scenario grows to.
const ROW_HEIGHT: f32 = 32.0;
const HOT_HEIGHT: f32 = 44.0;
/// Rows this run walks: the scenario's `proportion_rows` parameter, or [`ROWS`].
///
/// Read once by `main`, because a workload's shape is the scenario's business — the sweep exists so
/// the same probe can be recorded at several tree sizes — and passed down, because an environment
/// read inside a row would be the page measuring its own parameter lookup.
pub(crate) fn rows() -> usize {
    riode_bench::count_parameter("proportion_rows", ROWS)
}

const COLD_EVEN: u32 = 0xE2E5EC;
const COLD_ODD: u32 = 0xEDEFF3;
const HOT_FILL: u32 = 0xF3A7B8;
const INK: u32 = 0x2A2F3A;
/// The opacity the hot row drops to. Not 0: a fully transparent box can be culled, which would
/// measure the planner's skip rather than the composite it was asked for.
const HOT_OPACITY: f32 = 0.55;

/// What a frame changes. The whole point of the probe is that the tree, the change rate and the
/// number of changed nodes are identical across these, so the counters differ only by the kind of
/// work the change implies: a paint, a composite, or a layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `fill` — new ink in existing geometry: a repaint, no relayout.
    Colour,
    /// `opacity` — the same paint at a different alpha: a composite if the frame is layered.
    Opacity,
    /// `h` — a height change: the row's neighbours move, so this one is a relayout.
    Size,
    /// The same 32 changed rows, in a tree that does **not** read a per-frame signal.
    ///
    /// The other three arms decide which rows are hot from a signal every row reads, so every row is
    /// dirtied every frame by construction and `frame.dirtied_nodes` equals the row count whatever
    /// the framework does. That is the probe's shape, not the framework's behaviour, and it hides the
    /// question this workload exists to ask. Here the band reads the clock and nothing else does, so
    /// `dirtied_nodes` is 32 at any tree size and what grows with the tree is the framework's own
    /// walk — compile, damage, the per-frame passes that are proportional to the document.
    Pinned,
}

impl Kind {
    /// The kind a scenario's last id segment names, or `Colour` when it names none.
    pub(crate) fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("opacity") => Self::Opacity,
            Some("size") => Self::Size,
            Some("pinned") => Self::Pinned,
            _ => Self::Colour,
        }
    }

    /// The name this kind records as metadata, so a stored run says which probe it was.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Colour => "colour",
            Self::Opacity => "opacity",
            Self::Size => "size",
            Self::Pinned => "pinned",
        }
    }
}

#[component(name = "proportion::Page")]
pub fn Page(kind: Kind, count: usize) -> impl IntoElement {
    // The driver is the frame step, not input and not the clock: a windowed run and a headless one
    // walk the same sequence, and every measured frame moves the band instead of landing inside the
    // same sixtieth of a second as the one before it — which, on an uncapped window, is what a
    // clock-derived step does to all but a fraction of a percent of them.
    let hot = use_frame_steps().map(move |steps| {
        let steps = usize::try_from(steps).unwrap_or(usize::MAX);
        steps.wrapping_rem(count)
    });

    view! {
        <col w="fill" h="fill" gap=0.0>
            for index in 0..count {
                <ProbeRow index=index hot=hot.clone() kind=kind count=count />
            }
        </col>
    }
}

/// A row, told whether it is inside the sweeping band.
///
/// The band position is a `Computed<usize>` because that is what `Signal::map` returns, and a prop
/// can only be constructed from a type some `Into` reaches: naming `Signal<usize>` here would need a
/// `Computed`-to-`Signal` conversion that the reactive core does not have.
#[component(name = "proportion::ProbeRow")]
pub fn ProbeRow(
    index: usize,
    hot: Computed<usize>,
    kind: Kind,
    count: usize,
) -> impl IntoElement {
    // In the band that is sweeping: a wrapping distance test, so the band crosses the seam without
    // changing size, and every changed row is decided from one signal read.
    let is_hot = hot.map(move |current| {
        let behind = (index + count).wrapping_sub(current).wrapping_rem(count);
        behind < BAND
    });
    // Named `row_ink` rather than `fill`: `fill` is a prop marker type the expander names, and a
    // local of that name would shadow it in every `fill=` attribute in this function.
    let row_ink = if index.is_multiple_of(2) {
        COLD_EVEN
    } else {
        COLD_ODD
    };
    let label = format!("row {index:05} — pack my box with five dozen liquor jugs");
    // Every arm lays out the same text in the same box; only the changed entry differs.
    match kind {
        Kind::Colour => view! {
            <row w="fill" h=ROW_HEIGHT
                 fill=Prop::Static(Paint::solid(row_ink)).when(is_hot, Paint::solid(HOT_FILL))>
                <text color=INK>{label}</text>
            </row>
        }
        .into_element(),
        Kind::Opacity => view! {
            <row w="fill" h=ROW_HEIGHT fill=row_ink opacity=Prop::Static(1.0f32).when(is_hot, HOT_OPACITY)>
                <text color=INK>{label}</text>
            </row>
        }
        .into_element(),
        Kind::Size => view! {
            <row w="fill" h=Prop::Static(ROW_HEIGHT).when(is_hot, HOT_HEIGHT) fill=row_ink>
                <text color=INK>{label}</text>
            </row>
        }
        .into_element(),
        // `is_hot` is deliberately not evaluated here for a cold row: holding the computed is not
        // reading it, and the read is what would subscribe this node to the frame clock.
        Kind::Pinned if index >= BAND => view! {
            <row w="fill" h=ROW_HEIGHT fill=row_ink>
                <text color=INK>{label}</text>
            </row>
        }
        .into_element(),
        Kind::Pinned => view! {
            <row w="fill" h=ROW_HEIGHT
                 fill=Prop::Static(Paint::solid(row_ink))
                     .when(hot.map(|steps| steps % 2 == 0), Paint::solid(HOT_FILL))>
                <text color=INK>{label}</text>
            </row>
        }
        .into_element(),
    }
}
