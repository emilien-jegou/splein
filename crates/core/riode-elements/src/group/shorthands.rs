// Responsibility: Ergonomic Tailwind layout, alignment, and spacing shorthands for GroupElement.

use crate::group::GroupElement;
use riode_core::foundation::{
    Alignment, Direction, Distribution, Gap, Margin, Padding, Place,
};

pub trait GroupShorthands: Sized {
    fn col(self) -> Self;
    fn row(self) -> Self;
    fn justify(self, d: impl Into<Distribution>) -> Self;
    fn items(self, a: impl Into<Alignment>) -> Self;
    fn place(self, p: impl Into<Place>) -> Self;
    fn gap(self, g: impl Into<Gap>) -> Self;
    fn gap_x(self, px: impl riode_core::dsl::prop::Px) -> Self;
    fn gap_y(self, px: impl riode_core::dsl::prop::Px) -> Self;
    fn p(self, v: impl Into<Padding>) -> Self;
    fn px(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn py(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pt(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pb(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pl(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pr(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn m(self, v: impl Into<Margin>) -> Self;
    fn mx(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn my(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn mt(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn mb(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn ml(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn mr(self, v: impl riode_core::dsl::prop::Px) -> Self;
}

impl GroupElement {
    pub fn col_when(mut self, condition: impl Fn() -> bool + 'static) -> Self {
        self.push_conditional_layout(condition, |layout| {
            layout.layout.direction = Direction::Vertical
        });
        self
    }
    pub fn row_when(mut self, condition: impl Fn() -> bool + 'static) -> Self {
        self.push_conditional_layout(condition, |layout| {
            layout.layout.direction = Direction::Horizontal
        });
        self
    }
    pub fn justify_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        distribution: impl Into<Distribution>,
    ) -> Self {
        let distribution = distribution.into();
        self.push_conditional_layout(condition, move |layout| {
            layout.layout.distribution = distribution
        });
        self
    }
    pub fn items_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        alignment: impl Into<Alignment>,
    ) -> Self {
        let alignment = alignment.into();
        self.push_conditional_layout(condition, move |layout| layout.layout.alignment = alignment);
        self
    }
    pub fn place_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        place: impl Into<Place>,
    ) -> Self {
        let place = place.into();
        self.push_conditional_layout(condition, move |layout| {
            layout.layout.alignment = place.items;
            layout.layout.distribution = place.justify;
        });
        self
    }
    pub fn gap_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        gap: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let gap = gap.px();
        self.push_conditional_layout(condition, move |layout| layout.layout.gap = Gap::Fixed(gap));
        self
    }
    pub fn gap_x_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        gap: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let gap = gap.px();
        self.push_conditional_layout(condition, move |layout| layout.layout.gap_x = Some(gap));
        self
    }
    pub fn gap_y_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        gap: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let gap = gap.px();
        self.push_conditional_layout(condition, move |layout| layout.layout.gap_y = Some(gap));
        self
    }
    pub fn p_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::all(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn px_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::x(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn py_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::y(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn pt_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::top(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn pb_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::bottom(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn pl_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::left(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn pr_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let padding = Padding::right(padding.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.padding = layout.padding.merged(padding)
        });
        self
    }
    pub fn m_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::all(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn mx_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::x(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn my_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::y(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn mt_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::top(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn mb_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::bottom(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn ml_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::left(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }
    pub fn mr_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl riode_core::dsl::prop::Px,
    ) -> Self {
        let margin = Margin::right(margin.px());
        self.push_conditional_layout(condition, move |layout| {
            layout.margin = layout.margin.merged(margin)
        });
        self
    }

    pub fn col(mut self) -> Self {
        self.layout.direction = Direction::Vertical;
        self
    }
    pub fn row(mut self) -> Self {
        self.layout.direction = Direction::Horizontal;
        self
    }
    pub fn justify(mut self, d: impl Into<Distribution>) -> Self {
        self.layout.distribution = d.into();
        self
    }
    pub fn items(mut self, a: impl Into<Alignment>) -> Self {
        self.layout.alignment = a.into();
        self
    }
    /// CSS's `place-content` word: `items` + `justify` in one — one value
    /// sets both axes, two values are `<cross> <main>` (T2.1).
    pub fn place(mut self, p: impl Into<Place>) -> Self {
        let place = p.into();
        self.layout.alignment = place.items;
        self.layout.distribution = place.justify;
        self
    }
    /// One to two values: `gap=8` is both axes, `gap="8 16"` is the
    /// positional pair — main first, then cross (T2.2).
    pub fn gap(mut self, g: impl Into<Gap>) -> Self {
        self.layout.gap = g.into();
        self
    }
    // T5.5: the physical names point at the physical axes — `gap_x` is the
    // horizontal spacing in every direction, `gap_y` the vertical one. The
    // solver folds them into the flow-relative gap by direction.
    pub fn gap_x(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap_x = Some(px.px());
        self
    }
    pub fn gap_y(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap_y = Some(px.px());
        self
    }
    /// Padding on all four sides — `p=12`, or the whole box when the value
    /// is one: `p={Padding::symmetric(10.0, 20.0)}`.
    ///
    /// The box form is what makes `p="10 20"` a spelling at all: the literal
    /// grammar lowers each arity to the constructor that *is* that declaration
    /// (`all`, `symmetric`, `sides`), and each carries its own precedence rank,
    /// so a later `px=` still wins over `p="10 20"` exactly as it does in Rust.
    pub fn p(mut self, v: impl Into<Padding>) -> Self {
        self.padding = self.padding.merged(v.into());
        self
    }
    pub fn px(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::x(v.px()));
        self
    }
    pub fn py(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::y(v.px()));
        self
    }
    pub fn pt(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::top(v.px()));
        self
    }
    pub fn pb(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::bottom(v.px()));
        self
    }
    pub fn pl(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::left(v.px()));
        self
    }
    pub fn pr(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::right(v.px()));
        self
    }
    /// How readily this row gives way when its line overflows. `0` holds the size it asked for.
    pub fn shrink(mut self, factor: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.shrink = factor.px().max(0.0);
        self
    }
    /// Share of the parent's main-axis free space: `fill` is a weight of 1, so `grow=1` beside
    /// `grow=2` splits one to two.
    pub fn grow(mut self, weight: impl riode_core::dsl::prop::Px) -> Self {
        self.flex.grow = weight.px().max(0.0);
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
    pub fn m(mut self, v: impl Into<Margin>) -> Self {
        self.margin = self.margin.merged(v.into());
        self
    }
    pub fn mx(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::x(v.px()));
        self
    }
    pub fn my(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::y(v.px()));
        self
    }
    pub fn mt(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::top(v.px()));
        self
    }
    pub fn mb(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::bottom(v.px()));
        self
    }
    pub fn ml(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::left(v.px()));
        self
    }
    pub fn mr(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::right(v.px()));
        self
    }
}

impl GroupShorthands for GroupElement {
    fn col(self) -> Self {
        self.col()
    }
    fn row(self) -> Self {
        self.row()
    }
    fn justify(self, d: impl Into<Distribution>) -> Self {
        self.justify(d)
    }
    fn items(self, a: impl Into<Alignment>) -> Self {
        self.items(a)
    }
    fn place(self, p: impl Into<Place>) -> Self {
        self.place(p)
    }
    fn gap(self, g: impl Into<Gap>) -> Self {
        self.gap(g)
    }
    fn gap_x(self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.gap_x(px)
    }
    fn gap_y(self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.gap_y(px)
    }
    fn p(self, v: impl Into<Padding>) -> Self {
        self.p(v)
    }
    fn px(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.px(v)
    }
    fn py(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.py(v)
    }
    fn pt(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.pt(v)
    }
    fn pb(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.pb(v)
    }
    fn pl(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.pl(v)
    }
    fn pr(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.pr(v)
    }
    fn m(self, v: impl Into<Margin>) -> Self {
        self.m(v)
    }
    fn mx(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.mx(v)
    }
    fn my(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.my(v)
    }
    fn mt(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.mt(v)
    }
    fn mb(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.mb(v)
    }
    fn ml(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.ml(v)
    }
    fn mr(self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.mr(v)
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
        let col = GroupElement::default().col().gap(8.0).gap_x(16.0).gap_y(4.0);
        assert_eq!(col.layout.gap_x, Some(16.0));
        assert_eq!(col.layout.gap_y, Some(4.0));
        // Folded against the direction: a col's main axis is vertical, so main is `gap_y`.
        assert_eq!(col.layout.effective_gap().along(Direction::Vertical), (4.0, 16.0));

        let row = GroupElement::default().row().gap(8.0).gap_x(16.0);
        assert_eq!(row.layout.effective_gap().along(Direction::Horizontal), (16.0, 8.0));

        // An undeclared physical axis falls back to `gap`.
        let plain = GroupElement::default().col().gap(8.0);
        assert_eq!(plain.layout.effective_gap().along(Direction::Vertical), (8.0, 8.0));

        // And the pair form does not flip with the direction: `gap="8 16"` is 8 between rows and
        // 16 between columns in a `<col>` *and* in a `<row>`.
        let pair = Gap::from("8 16");
        assert_eq!(pair.along(Direction::Vertical), (8.0, 16.0));
        assert_eq!(pair.along(Direction::Horizontal), (16.0, 8.0));
    }
}
