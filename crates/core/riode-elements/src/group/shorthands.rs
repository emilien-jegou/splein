// Responsibility: Ergonomic Tailwind layout, alignment, and spacing shorthands for GroupElement.

use crate::group::GroupElement;
use riode_core::foundation::*;
use riode_core::reactive::prop::IntoProp;

pub trait GroupShorthands: Sized {
    fn col(self) -> Self;
    fn row(self) -> Self;
    fn w<P: IntoProp<Size>>(self, p: P) -> Self;
    fn h<P: IntoProp<Size>>(self, p: P) -> Self;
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
    fn opacity(self, o: f32) -> Self;
}

impl GroupElement {
    pub fn col(mut self) -> Self {
        self.layout.direction = Direction::Vertical;
        self
    }
    pub fn row(mut self) -> Self {
        self.layout.direction = Direction::Horizontal;
        self
    }
    pub fn w<P: IntoProp<Size>>(self, p: P) -> Self {
        self.width(p)
    }
    pub fn h<P: IntoProp<Size>>(self, p: P) -> Self {
        self.height(p)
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
    pub fn gap(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap = Gap::Fixed(px.px());
        self
    }
    pub fn gap_x(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap = self.layout.gap.with_main(px.px());
        self
    }
    pub fn gap_y(mut self, px: impl riode_core::dsl::prop::Px) -> Self {
        self.layout.gap = self.layout.gap.with_cross(px.px());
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
    pub fn opacity(mut self, _o: f32) -> Self {
        self.has_layer = true;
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
    fn w<P: IntoProp<Size>>(self, p: P) -> Self {
        self.w(p)
    }
    fn h<P: IntoProp<Size>>(self, p: P) -> Self {
        self.h(p)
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
    fn opacity(self, o: f32) -> Self {
        self.opacity(o)
    }
}
