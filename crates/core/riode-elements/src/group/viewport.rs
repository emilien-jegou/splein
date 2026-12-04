// Responsibility: The `<scroll>` viewport tag — the group element that scrolls its content.

/// Builds a `<scroll>`: a group that is a scroll viewport, with its axis stated on the tag.
///
/// The counterpart of [`col`](super::col)/[`row`](super::row) for the *viewport* question. A
/// viewport is a mode, not a tune: it clips, it keeps the preload band, it applies the scroll
/// damage rule, it owns an offset and a rubber band — so it is a tag, and `<g>`/`<col>`/`<row>`
/// refuse the vocabulary (`axis`, `overscroll`, `scroll_offset_*`) the way `<g>` refuses `gap`.
///
/// `axis=` is required: a viewport that cannot say which way it scrolls is exactly the shape
/// this tag exists to remove. It also states the content's main axis, so `<scroll axis="vertical">`
/// is a column that scrolls — the flow and the viewport are one fact, decided once.
pub fn build() -> super::GroupElement {
    super::group()
}
