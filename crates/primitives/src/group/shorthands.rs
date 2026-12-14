// Responsibility: Ergonomic Tailwind layout, alignment, and spacing shorthands for GroupElement.

use crate::group::flow_overrides::flow_field;
use crate::group::GroupElement;
use riode_core::reactive::prop::{IntoLength, IntoProp};
use riode_core::foundation::{
    Alignment, Direction, Distribution, Gap, Inset, Margin, Padding, Place,
};

pub trait GroupShorthands: Sized {
    fn col(self) -> Self;
    fn row(self) -> Self;
    fn justify(self, d: impl IntoProp<Distribution>) -> Self;
    fn items(self, a: impl IntoProp<Alignment>) -> Self;
    fn place(self, p: impl IntoProp<Place>) -> Self;
    fn gap(self, g: impl IntoProp<Gap>) -> Self;
    fn gap_x(self, distance: impl IntoLength) -> Self;
    fn gap_y(self, distance: impl IntoLength) -> Self;
    fn p(self, v: impl IntoProp<Padding>) -> Self;
    fn px(self, v: impl IntoProp<Inset>) -> Self;
    fn py(self, v: impl IntoProp<Inset>) -> Self;
    fn pt(self, v: impl IntoProp<Inset>) -> Self;
    fn pb(self, v: impl IntoProp<Inset>) -> Self;
    fn pl(self, v: impl IntoProp<Inset>) -> Self;
    fn pr(self, v: impl IntoProp<Inset>) -> Self;
    fn m(self, v: impl IntoProp<Margin>) -> Self;
    fn mx(self, v: impl IntoProp<Inset>) -> Self;
    fn my(self, v: impl IntoProp<Inset>) -> Self;
    fn mt(self, v: impl IntoProp<Inset>) -> Self;
    fn mb(self, v: impl IntoProp<Inset>) -> Self;
    fn ml(self, v: impl IntoProp<Inset>) -> Self;
    fn mr(self, v: impl IntoProp<Inset>) -> Self;
}

impl GroupElement {
    /// The main axis, as an arm of its own: `if @wide { col }` is this setter under a gate.
    pub fn col(mut self) -> Self {
        let base = self.layout.direction;
        let current = self.flow.direction.take();
        self.flow.direction = flow_field(&self.condition(), current, base, Direction::Vertical);
        self
    }
    pub fn row(mut self) -> Self {
        let base = self.layout.direction;
        let current = self.flow.direction.take();
        self.flow.direction = flow_field(&self.condition(), current, base, Direction::Horizontal);
        self
    }
    pub fn justify(mut self, d: impl IntoProp<Distribution>) -> Self {
        let base = self.layout.distribution;
        let current = self.flow.distribution.take();
        self.flow.distribution = flow_field(&self.condition(), current, base, d);
        self
    }
    pub fn items(mut self, a: impl IntoProp<Alignment>) -> Self {
        let base = self.layout.alignment;
        let current = self.flow.alignment.take();
        self.flow.alignment = flow_field(&self.condition(), current, base, a);
        self
    }
    /// CSS's `place-content` word: `items` + `justify` in one — one value
    /// sets both axes, two values are `<cross> <main>` (T2.1).
    pub fn place(mut self, p: impl IntoProp<Place>) -> Self {
        let place = p.into_prop();
        let (base_a, base_d) = (self.layout.alignment, self.layout.distribution);
        let (current_a, current_d) = (self.flow.alignment.take(), self.flow.distribution.take());
        self.flow.alignment = flow_field(&self.condition(), current_a, base_a, place.clone().map(|p| p.items));
        self.flow.distribution = flow_field(&self.condition(), current_d, base_d, place.map(|p| p.justify));
        self
    }
    /// One to two values: `gap=8` is both axes, `gap="8pt 16pt"` is the
    /// positional pair — main first, then cross (T2.2).
    pub fn gap(mut self, g: impl IntoProp<Gap>) -> Self {
        let base = self.layout.gap;
        let current = self.flow.gap.take();
        self.flow.gap = flow_field(&self.condition(), current, base, g);
        self
    }
    // T5.5: the physical names point at the physical axes — `gap_x` is the
    // horizontal spacing in every direction, `gap_y` the vertical one. The
    // solver folds them into the flow-relative gap by direction.
    pub fn gap_x(mut self, distance: impl IntoLength) -> Self {
        let base = self.layout.gap_x;
        let current = self.flow.gap_x.take();
        self.flow.gap_x = flow_field(&self.condition(), current, base, distance.into_length().map(Some));
        self
    }
    pub fn gap_y(mut self, distance: impl IntoLength) -> Self {
        let base = self.layout.gap_y;
        let current = self.flow.gap_y.take();
        self.flow.gap_y = flow_field(&self.condition(), current, base, distance.into_length().map(Some));
        self
    }
    /// Padding on all four sides — `p=12`, or a live amount: `p={space}`.
    ///
    /// Every padding shorthand is a *part* of one field, so `p=12 px=4` is two parts merged by
    /// `Padding`'s own precedence (the more specific declaration wins, an equal one wins by write
    /// order), and a part may be a signal — it composes with the parts around it instead of replacing
    /// them. The literal grammar lowers `p="10pt 20pt"` to the same parts (`p` then `px`/`py` per arity).
    pub fn p(mut self, v: impl IntoProp<Padding>) -> Self {
        self = self.merge_padding(v.into_prop());
        self
    }
    pub fn px(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::x_inset));
        self
    }
    pub fn py(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::y_inset));
        self
    }
    pub fn pt(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::top_inset));
        self
    }
    pub fn pb(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::bottom_inset));
        self
    }
    pub fn pl(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::left_inset));
        self
    }
    pub fn pr(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_padding(v.into_prop().map(Padding::right_inset));
        self
    }
    pub fn min_w(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.min_width = Some(px.px());
        self
    }
    pub fn max_w(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.max_width = Some(px.px());
        self
    }
    pub fn min_h(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.min_height = Some(px.px());
        self
    }
    pub fn max_h(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.max_height = Some(px.px());
        self
    }
    /// Margin on all four sides, or a whole box — the outer twin of [`p`](Self::p).
    pub fn m(mut self, v: impl IntoProp<Margin>) -> Self {
        self = self.merge_margin(v.into_prop());
        self
    }
    pub fn mx(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::x_inset));
        self
    }
    pub fn my(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::y_inset));
        self
    }
    pub fn mt(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::top_inset));
        self
    }
    pub fn mb(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::bottom_inset));
        self
    }
    pub fn ml(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::left_inset));
        self
    }
    pub fn mr(mut self, v: impl IntoProp<Inset>) -> Self {
        self = self.merge_margin(v.into_prop().map(Margin::right_inset));
        self
    }
}

impl GroupShorthands for GroupElement {
    fn col(self) -> Self {
        GroupElement::col(self)
    }
    fn row(self) -> Self {
        GroupElement::row(self)
    }
    fn justify(self, d: impl IntoProp<Distribution>) -> Self {
        GroupElement::justify(self, d)
    }
    fn items(self, a: impl IntoProp<Alignment>) -> Self {
        GroupElement::items(self, a)
    }
    fn place(self, p: impl IntoProp<Place>) -> Self {
        GroupElement::place(self, p)
    }
    fn gap(self, g: impl IntoProp<Gap>) -> Self {
        GroupElement::gap(self, g)
    }
    fn gap_x(self, distance: impl IntoLength) -> Self {
        self.gap_x(distance)
    }
    fn gap_y(self, distance: impl IntoLength) -> Self {
        self.gap_y(distance)
    }
    fn p(self, v: impl IntoProp<Padding>) -> Self {
        GroupElement::p(self, v)
    }
    fn px(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::px(self, v)
    }
    fn py(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::py(self, v)
    }
    fn pt(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::pt(self, v)
    }
    fn pb(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::pb(self, v)
    }
    fn pl(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::pl(self, v)
    }
    fn pr(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::pr(self, v)
    }
    fn m(self, v: impl IntoProp<Margin>) -> Self {
        GroupElement::m(self, v)
    }
    fn mx(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::mx(self, v)
    }
    fn my(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::my(self, v)
    }
    fn mt(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::mt(self, v)
    }
    fn mb(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::mb(self, v)
    }
    fn ml(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::ml(self, v)
    }
    fn mr(self, v: impl IntoProp<Inset>) -> Self {
        GroupElement::mr(self, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The physical axes stay physical, and the pair form is physical too — so the *same* pair
    /// means the same two gaps whatever direction the container flows in. This is the test that
    /// fails if `gap` ever becomes logical again.
    #[test]
    fn every_gap_spelling_names_a_direction_rather_than_an_axis() {
        // The read every consumer uses: the live fields folded over the static base.
        let layout = |el: &GroupElement| el.flow.fold(el.layout.clone());
        let col = GroupElement::default().col().gap(8.0).gap_x(16.0).gap_y(4.0);
        assert_eq!(layout(&col).gap_x, Some(riode_core::foundation::Length::from(16.0)));
        assert_eq!(layout(&col).gap_y, Some(riode_core::foundation::Length::from(4.0)));
        // Folded against the direction: a col's main axis is vertical, so main is `gap_y`.
        assert_eq!(layout(&col).effective_gap().along(Direction::Vertical), (4.0, 16.0));

        let row = GroupElement::default().row().gap(8.0).gap_x(16.0);
        assert_eq!(layout(&row).effective_gap().along(Direction::Horizontal), (16.0, 8.0));

        // An undeclared physical axis falls back to `gap`.
        let plain = GroupElement::default().col().gap(8.0);
        assert_eq!(layout(&plain).effective_gap().along(Direction::Vertical), (8.0, 8.0));

        // And the pair form does not flip with the direction: `gap="8pt 16pt"` is 8 between rows and
        // 16 between columns in a `<col>` *and* in a `<row>`.
        let pair = Gap::from("8pt 16pt");
        assert_eq!(pair.along(Direction::Vertical), (8.0, 16.0));
        assert_eq!(pair.along(Direction::Horizontal), (16.0, 8.0));
    }
}
