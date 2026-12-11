// Responsibility: The `<row>` flow tag — the horizontal preset of the group element.

/// Builds a `<row>`: the [`group`](super::group) element with a horizontal main axis.
///
/// The counterpart of [`col`](super::col). `<row>` is the explicit spelling of what
/// a bare `<g>` used to inherit, so an authored flow never depends on a default.
pub fn build() -> super::GroupElement {
    super::group().row()
}
