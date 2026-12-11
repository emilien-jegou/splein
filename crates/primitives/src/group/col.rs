// Responsibility: The `<col>` flow tag — the vertical preset of the group element.

/// Builds a `<col>`: the [`group`](super::group) element with a vertical main axis.
///
/// The tag exists so flow is *stated*, not inferred from `<g>`. Everything a group
/// accepts, a `<col>` accepts — the only difference is the main axis, so a `<col>`
/// never needs to declare `col` and cannot accidentally declare `row`.
pub fn build() -> super::GroupElement {
    super::group().col()
}
