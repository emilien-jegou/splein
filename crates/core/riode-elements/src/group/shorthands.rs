// Responsibility: Ergonomic Tailwind layout, alignment, and spacing shorthands for GroupElement.

use crate::group::GroupElement;
use riode_core::foundation::*;

pub trait GroupShorthands: Sized {
    fn col(self) -> Self;
    fn row(self) -> Self;
    fn align(self, a: impl Into<PhysAlign>) -> Self;
    fn align_h(self, a: impl Into<PhysAlign>) -> Self;
    fn align_v(self, a: impl Into<PhysAlign>) -> Self;
    fn gap(self, px: impl riode_core::dsl::prop::Px) -> Self;
    fn gap_x(self, px: impl riode_core::dsl::prop::Px) -> Self;
    fn gap_y(self, px: impl riode_core::dsl::prop::Px) -> Self;
    fn p(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn px(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn py(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pt(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pb(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pl(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn pr(self, v: impl riode_core::dsl::prop::Px) -> Self;
    fn m(self, v: impl riode_core::dsl::prop::Px) -> Self;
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
    pub fn align_h_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        alignment: impl Into<PhysAlign>,
    ) -> Self {
        let distribution = alignment.into().as_distribution();
        self.push_conditional_layout(condition, move |layout| {
            layout.layout.distribution = distribution
        });
        self
    }
    pub fn align_v_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        alignment: impl Into<PhysAlign>,
    ) -> Self {
        let alignment = alignment.into().as_alignment();
        self.push_conditional_layout(condition, move |layout| layout.layout.alignment = alignment);
        self
    }
    pub fn align_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        alignment: impl Into<PhysAlign>,
    ) -> Self {
        let alignment = alignment.into();
        let distribution = alignment.as_distribution();
        let alignment = alignment.as_alignment();
        self.push_conditional_layout(condition, move |layout| {
            layout.layout.distribution = distribution;
            layout.layout.alignment = alignment;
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
    pub fn align_h(mut self, a: impl Into<PhysAlign>) -> Self {
        self.layout.distribution = a.into().as_distribution();
        self
    }
    pub fn align_v(mut self, a: impl Into<PhysAlign>) -> Self {
        self.layout.alignment = a.into().as_alignment();
        self
    }
    pub fn align(self, a: impl Into<PhysAlign>) -> Self {
        let val: PhysAlign = a.into();
        self.align_h(val).align_v(val)
    }
    /// CSS's `justify-content` word: the main-axis distribution (T2.1).
    pub fn justify(self, a: impl Into<PhysAlign>) -> Self {
        let val: PhysAlign = a.into();
        self.align_h(val)
    }
    /// CSS's `align-items` word: the cross-axis alignment (T2.1).
    pub fn items(self, a: impl Into<PhysAlign>) -> Self {
        let val: PhysAlign = a.into();
        self.align_v(val)
    }
    /// CSS's `place-content` word: `align` + `justify` in one (T2.1).
    pub fn place(self, a: impl Into<PhysAlign>) -> Self {
        self.align(a)
    }
    pub fn gap(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap = Gap::Fixed(px.px());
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
    pub fn p(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.padding = self.padding.merged(Padding::all(v.px()));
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
    pub fn m(mut self, v: impl riode_core::dsl::prop::Px) -> Self {
        self.margin = self.margin.merged(Margin::all(v.px()));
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
    fn align_h(self, a: impl Into<PhysAlign>) -> Self {
        self.align_h(a)
    }
    fn align_v(self, a: impl Into<PhysAlign>) -> Self {
        self.align_v(a)
    }
    fn align(self, a: impl Into<PhysAlign>) -> Self {
        self.align(a)
    }
    fn gap(self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.gap(px)
    }
    fn gap_x(self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.gap_x(px)
    }
    fn gap_y(self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.gap_y(px)
    }
    fn p(self, v: impl riode_core::dsl::prop::Px) -> Self {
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
    fn m(self, v: impl riode_core::dsl::prop::Px) -> Self {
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

    #[test]
    fn physical_gap_shorthands_mean_x_and_y_in_every_direction() {
        let col = GroupElement::default().col().gap(8.0).gap_x(16.0).gap_y(4.0);
        assert_eq!(col.layout.gap_x, Some(16.0));
        assert_eq!(col.layout.gap_y, Some(4.0));
        // Folded: in a col, y is the main axis and x the cross one.
        assert_eq!(col.layout.effective_gap().main_px(), 4.0);
        assert_eq!(col.layout.effective_gap().cross_px(), 16.0);

        let row = GroupElement::default().row().gap(8.0).gap_x(16.0);
        assert_eq!(row.layout.effective_gap().main_px(), 16.0);
        assert_eq!(row.layout.effective_gap().cross_px(), 8.0);

        // An undeclared physical axis falls back to `gap`.
        let plain = GroupElement::default().col().gap(8.0);
        assert_eq!(plain.layout.effective_gap().main_px(), 8.0);
        assert_eq!(plain.layout.effective_gap().cross_px(), 8.0);
    }
}
