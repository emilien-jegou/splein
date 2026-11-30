// Responsibility: Shared layout and positioning property block for leaf elements.

use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::foundation::{Anchor, AspectRatio, Key, LayerPaint, Mask, Padding, Size, Sizing};
use crate::reactive::prop::{IntoProp, Prop};

/// The outer layout properties every leaf element shares.
#[derive(Clone)]
pub struct LeafProps {
    pub key: Option<Key>,
    pub core: CoreProps,
    pub width: Option<Sizing>,
    pub height: Option<Sizing>,
    pub aspect_ratio: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub padding: Padding,
    pub anchor: Option<Anchor>,
    pub is_absolute: bool,
    pub is_overlay: bool,
    pub has_layer: bool,
    /// Whether this leaf is drawn at all, the same fact `visible` states on a group.
    pub visible: bool,
    /// Whether the leaf's paint is cut to its own box, exactly as `clip` is on a group.
    ///
    /// The engine already pushes the clip from `NodeStyle::clip` for every node, so this is the one
    /// field it takes to make `<img clip>` mean what `<g clip>` means.
    pub clip: bool,
    /// What the leaf paints around its own content: a shape, a mask, an opacity chain.
    ///
    /// A leaf has no box to hang a material on, but it does have an isolated layer once it asks for
    /// one, and a layer carries the same bundle a node does. So the four things a leaf was missing —
    /// `rounded`, `shape`, `clip`, `opacity` — are this one field plus the flag beside it, and a
    /// caller who owns paint stages authors them where stages live (`riode-primitives`).
    pub paint: LayerPaint,
}

impl Default for LeafProps {
    /// Written out rather than derived, because `visible` defaults to `true`: a derived `Default`
    /// would make every leaf in the tree invisible, which is the exact shape of a regression that
    /// only a scene probe catches.
    fn default() -> Self {
        Self {
            key: None,
            core: CoreProps::default(),
            width: None,
            height: None,
            aspect_ratio: None,
            x: None,
            y: None,
            padding: Padding::ZERO,
            anchor: None,
            is_absolute: false,
            is_overlay: false,
            has_layer: false,
            visible: true,
            clip: false,
            paint: LayerPaint::default(),
        }
    }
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
        p.width = Some(Sizing::of(Size::Fixed(w)));
        p.height = Some(Sizing::of(Size::Fixed(h)));
        self
    }

    fn w(mut self, w: impl IntoProp<Sizing>) -> Self {
        if let Prop::Static(s) = w.into_prop() {
            self.leaf().width = Some(s);
        }
        self
    }

    fn h(mut self, h: impl IntoProp<Sizing>) -> Self {
        if let Prop::Static(s) = h.into_prop() {
            self.leaf().height = Some(s);
        }
        self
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

    /// Whether this leaf is drawn at all. The box keeps its slot, `visible` on a group too.
    fn visible(mut self, on: impl Into<bool>) -> Self {
        self.leaf().visible = on.into();
        self
    }

    /// Cuts this leaf's paint to its own box.
    fn clip(mut self, on: impl Into<bool>) -> Self {
        self.leaf().clip = on.into();
        self
    }

    /// Multiplies this leaf's alpha by `mask`'s coverage, e.g. `Mask::new(MaskBox::new(999.0))` for
    /// a circle.
    ///
    /// A mask cuts what the *layer* produced, so asking for one also asks for the layer: without it
    /// the coverage would apply to a surface a leaf does not have, which is a mask that changes
    /// nothing.
    fn mask(mut self, mask: Mask) -> Self {
        let leaf = self.leaf();
        leaf.has_layer = true;
        leaf.paint.mask = Some(mask);
        self
    }

    /// The whole paint bundle around this leaf's content, for a caller that authored its stages.
    ///
    /// A non-empty bundle opens a layer for the same reason a mask does: its chains run on the
    /// layer's phases, not on a surface a leaf never draws.
    fn paint(mut self, paint: LayerPaint) -> Self {
        let leaf = self.leaf();
        leaf.has_layer |= !paint.is_empty();
        leaf.paint = paint;
        self
    }
}
