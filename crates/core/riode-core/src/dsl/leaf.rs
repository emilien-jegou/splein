// Responsibility: Shared layout and positioning property block for leaf elements.

use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::foundation::{Anchor, AspectRatio, Key, Padding, Size};
use crate::reactive::prop::{IntoProp, Prop};

/// The outer layout properties every leaf element shares.
#[derive(Clone, Default)]
pub struct LeafProps {
    pub key: Option<Key>,
    pub core: CoreProps,
    pub width: Option<Size>,
    pub height: Option<Size>,
    pub aspect_ratio: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub padding: Padding,
    pub anchor: Option<Anchor>,
    pub is_absolute: bool,
    pub is_overlay: bool,
    pub has_layer: bool,
}

impl HasCoreProps for LeafProps {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.core
    }
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.core
    }
}

/// Fluent leaf property setters shared by leaf element builders.
pub trait LeafBuilder: HasCoreProps + Sized {
    fn leaf(&mut self) -> &mut LeafProps;

    fn key<K: Into<Key>>(mut self, k: K) -> Self {
        self.leaf().key = Some(k.into());
        self
    }

    fn size(mut self, w: f32, h: f32) -> Self {
        let p = self.leaf();
        p.width = Some(Size::Fixed(w));
        p.height = Some(Size::Fixed(h));
        self
    }

    fn w(mut self, w: impl IntoProp<Size>) -> Self {
        if let Prop::Static(s) = w.into_prop() {
            self.leaf().width = Some(s);
        }
        self
    }

    fn width(self, w: impl IntoProp<Size>) -> Self {
        self.w(w)
    }

    fn h(mut self, h: impl IntoProp<Size>) -> Self {
        if let Prop::Static(s) = h.into_prop() {
            self.leaf().height = Some(s);
        }
        self
    }

    fn height(self, h: impl IntoProp<Size>) -> Self {
        self.h(h)
    }

    fn ratio(mut self, ratio: impl Into<AspectRatio>) -> Self {
        self.leaf().aspect_ratio = Some(ratio.into().ratio());
        self
    }

    fn absolute(mut self, is_abs: impl Into<bool>) -> Self {
        self.leaf().is_absolute = is_abs.into();
        self
    }

    fn x(mut self, x: impl IntoProp<f32>) -> Self {
        let p = self.leaf();
        if let Prop::Static(v) = x.into_prop() {
            p.x = Some(v);
        }
        p.is_absolute = true;
        self
    }

    fn y(mut self, y: impl IntoProp<f32>) -> Self {
        let p = self.leaf();
        if let Prop::Static(v) = y.into_prop() {
            p.y = Some(v);
        }
        p.is_absolute = true;
        self
    }

    fn padding(mut self, pd: impl Into<Padding>) -> Self {
        self.leaf().padding = self.leaf().padding.merged(pd.into());
        self
    }

    fn anchor(mut self, a: impl Into<Anchor>) -> Self {
        let p = self.leaf();
        p.anchor = Some(a.into());
        p.is_absolute = true;
        self
    }

    fn overlay(mut self, on: bool) -> Self {
        self.leaf().is_overlay = on;
        self
    }
}
