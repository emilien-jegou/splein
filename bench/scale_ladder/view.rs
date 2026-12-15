// Responsibility: The scaling ladder's page — a constant viewport over a tree whose item count is the
// scenario's parameter, with a sweeping band of items changing every frame.

use riode::prelude::*;
use riode::paint::props::{fill, rounded};

/// Items walked when the scenario does not scale them.
pub(crate) const ITEMS: usize = 100_000;
/// Items the frame changes at once. A band, so the changed fraction stays visible at every rung of
/// the ladder instead of vanishing as the tree grows.
const BAND: usize = 32;
const ITEM_HEIGHT: f32 = 24.0;

/// Items this run walks: the scenario's `ladder_items` parameter, or [`ITEMS`].
///
/// Read once by `main` and passed down: the sweep is what makes the ladder a ladder, and an
/// environment read inside an item's reactive closure would run per item per frame.
pub(crate) fn items() -> usize {
    riode_bench::count_parameter("ladder_items", ITEMS)
}

/// What an item is made of. The ladder sweeps this because the three cost different things: a box is
/// a quad, a box with a radius is tessellated, and a run of text is shaped and rasterized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Box,
    Rounded,
    Text,
}

impl ItemKind {
    /// The kind a scenario's last id segment names, or `Box` when it names none.
    pub(crate) fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("rounded") => Self::Rounded,
            Some("text") => Self::Text,
            _ => Self::Box,
        }
    }

    /// The name this kind records as metadata.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Rounded => "rounded",
            Self::Text => "text",
        }
    }
}

#[component(name = "scale_ladder::Page")]
pub fn Page(kind: ItemKind, count: usize) -> impl IntoElement {
    // One step per frame, so every measured frame changes its band: a clock-derived step would leave
    // the great majority of an uncapped window's frames unchanged, and the ladder would measure how
    // cheap an idle frame is.
    let hot = use_frame_steps().map(move |steps| {
        let steps = usize::try_from(steps).unwrap_or(usize::MAX);
        steps.wrapping_rem(count)
    });
    view! {
        <col w="fill" h="fill" gap=0.0>
            for index in 0..count {
                <LadderItem index=index hot=hot.clone() kind=kind count=count />
            }
        </col>
    }
}

#[component(name = "scale_ladder::LadderItem")]
pub fn LadderItem(
    index: usize,
    // `Signal::map` yields a `Computed`, and no `Into<Signal>` exists for one, so the prop names the
    // type the parent actually holds.
    hot: Computed<usize>,
    kind: ItemKind,
    count: usize,
) -> impl IntoElement {
    let is_hot = hot.map(move |current| {
        let behind = (index + count).wrapping_sub(current).wrapping_rem(count);
        behind < BAND
    });
    // `row_ink`, not `fill`: the latter is a prop marker type, and a local of that name shadows it
    // in the `fill=` attributes below.
    let row_ink = if index.is_multiple_of(2) {
        0xE2E5EC
    } else {
        0xEDEFF3
    };
    let hot_fill = 0xF3A7B8;
    match kind {
        ItemKind::Box => view! {
            <row w="fill" h=ITEM_HEIGHT fill=Prop::Static(Paint::solid(row_ink)).when(is_hot, Paint::solid(hot_fill)) />
        }
        .into_element(),
        ItemKind::Rounded => view! {
            <row
                w="fill"
                h=ITEM_HEIGHT
                rounded=Prop::Static(8.0f32).when(is_hot.clone(), 18.0)
                fill=Prop::Static(Paint::solid(row_ink)).when(is_hot, Paint::solid(hot_fill))
            />
        }
        .into_element(),
        ItemKind::Text => view! {
            <row w="fill" h=ITEM_HEIGHT fill=Prop::Static(Paint::solid(row_ink)).when(is_hot, Paint::solid(hot_fill))>
                <text color=0x2A2F3A>{format!("item {index:06} — pack my box")}</text>
            </row>
        }
        .into_element(),
    }
}
