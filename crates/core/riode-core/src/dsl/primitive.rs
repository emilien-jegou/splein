// Responsibility: Shared layout and positioning property block for leaf elements.

use crate::dsl::core_props::{CoreElement, CoreProps, HasCoreProps};
use crate::reactive::prop::IntoProp;
use crate::foundation::{
    Anchor, AspectRatio, Key, LayerPaint, Mask, Padding, Position, Size, Sizing,
};

/// One leaf paint prop whose value is not known until it is read: a producer, a signal or a
/// provider read on `<img rounded={r}>`.
///
/// It is kept rather than evaluated because a leaf's bundle lands on its *node style*, and the
/// scheduler already re-evaluates a `paint` binding there — so a live bundle prop costs one rule, the
/// same rule a `<g rounded={r}>` costs, and no per-leaf plumbing.
#[derive(Clone)]
pub struct LivePaintWrite {
    apply: std::rc::Rc<dyn Fn(&mut LayerPaint)>,
}

/// The outer layout properties every leaf element shares.
#[derive(Clone)]
pub struct PrimitiveProps {
    pub key: Option<Key>,
    pub core: CoreProps,
    pub width: Option<Sizing>,
    pub height: Option<Sizing>,
    pub aspect_ratio: Option<f32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub padding: Padding,
    pub anchor: Option<Anchor>,
    pub position: Position,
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
    /// Closures this leaf's node responds to (`<text on:click>`), installed
    /// at reconcile the way a group's handler set is.
    pub handlers: crate::input::HandlerSet,
    /// The geometry handle `ref={...}` binds to this leaf.
    ///
    /// A leaf is a node like any other, so a ref bound here reads its rect and
    /// — through the same `bind` call a group makes — subscribes to the typed
    /// events routed to it. Without this field a leaf ref bound happily and
    /// then received nothing, because nothing installed its listener table.
    pub element_ref: Option<super::element_ref::ElementRef>,
    /// The paint props whose value is not known until it is read — see [`LivePaintWrite`].
    pub live_paint: Vec<LivePaintWrite>,
}

impl Default for PrimitiveProps {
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
            position: Position::Flow,
            is_overlay: false,
            has_layer: false,
            visible: true,
            clip: false,
            paint: LayerPaint::default(),
            handlers: Default::default(),
            element_ref: None,
            live_paint: Vec::new(),
        }
    }
}

impl PrimitiveProps {
    /// The rule a live paint prop installs, when there is one: the bundle restated from the value
    /// the caller wrote, plus every write whose value is read.
    ///
    /// `None` for a leaf whose paint props were all values, so a static leaf carries no rule and
    /// re-paints exactly as it did before the feature existed.
    pub fn paint_rule(&self) -> Option<std::rc::Rc<dyn Fn() -> LayerPaint>> {
        if self.live_paint.is_empty() {
            return None;
        }
        let base = self.paint.clone();
        let writes = self.live_paint.clone();
        Some(std::rc::Rc::new(move || {
            let mut paint = base.clone();
            for write in &writes {
                (write.apply)(&mut paint);
            }
            paint
        }))
    }

    /// Binds a `ref={...}` handle to this leaf.
    ///
    /// A portal anchor is ignored: a leaf mounts no children, so there is nothing for one to land
    /// in. Every leaf builder — `<text>`, `<img>`, `<svg>`, `<vec>` — routes here, so the rule is
    /// stated once rather than four times.
    pub fn set_ref(&mut self, handle: impl Into<super::ref_target::RefTarget>) {
        if let super::ref_target::RefTarget::Element(handle) = handle.into() {
            self.element_ref = Some(handle);
        }
    }
}

impl HasCoreProps for PrimitiveProps {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        &self.core
    }
}

impl CoreElement for PrimitiveProps {
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps {
        &mut self.core
    }
}

/// Fluent leaf property setters shared by leaf element builders.
pub trait PrimitiveBuilder: CoreElement + Sized {
    fn leaf(&mut self) -> &mut PrimitiveProps;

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

    fn w(mut self, w: impl Into<Sizing>) -> Self {
        self.leaf().width = Some(w.into());
        self
    }

    fn h(mut self, h: impl Into<Sizing>) -> Self {
        self.leaf().height = Some(h.into());
        self
    }

    fn ratio(mut self, ratio: impl Into<AspectRatio>) -> Self {
        self.leaf().aspect_ratio = Some(ratio.into().ratio());
        self
    }

    fn absolute(mut self, is_abs: impl Into<bool>) -> Self {
        self.leaf().position = if is_abs.into() {
            Position::Absolute
        } else {
            Position::Flow
        };
        self
    }

    fn x(mut self, x: f32) -> Self {
        let p = self.leaf();
        p.x = Some(x);
        p.position = Position::Absolute;
        self
    }

    fn y(mut self, y: f32) -> Self {
        let p = self.leaf();
        p.y = Some(y);
        p.position = Position::Absolute;
        self
    }

    fn padding(mut self, pd: impl Into<Padding>) -> Self {
        self.leaf().padding = self.leaf().padding.merged(pd.into());
        self
    }

    fn anchor(mut self, a: impl Into<Anchor>) -> Self {
        let p = self.leaf();
        p.anchor = Some(a.into());
        p.position = Position::Absolute;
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

    /// A named paint property, written on a leaf exactly as on a box: `rounded=12`, `blur=8`,
    /// `mask={…}`.
    ///
    /// A leaf has no surface of its own, so the prop lands on the bundle its *layer* carries — the
    /// same place [`mask`](Self::mask) and [`paint`](Self::paint) write — and asking for one asks for
    /// the layer: without it the stage would run on a surface a leaf never draws, which is a prop
    /// that changes nothing.
    ///
    /// The prop is live in the same sense `<g rounded={r}>` is: a value lands on the bundle now, and
    /// a producer, a signal or a provider read is kept and restated on the paint drain. The bundle is
    /// the leaf's *node style*, so the rule is the one every box already has — no per-leaf plumbing.
    fn prop<P: crate::dsl::PaintSlot>(mut self, args: impl IntoProp<P::Args>) -> Self
    where
        P::Args: Clone,
    {
        let prop = args.into_prop();
        let leaf = self.leaf();
        leaf.has_layer = true;
        if prop.is_dynamic() {
            leaf.live_paint.push(LivePaintWrite {
                apply: std::rc::Rc::new(move |paint: &mut LayerPaint| {
                    P::apply(P::build(prop.evaluate()), paint)
                }),
            });
        } else {
            P::apply(P::build(prop.evaluate()), &mut leaf.paint);
        }
        self
    }

    /// Binds a geometry handle to this leaf, the way `ref={...}` binds one to a group.
    ///
    /// Both halves of the handle need the node id: the rect read, and the typed
    /// listener table that `ref.subscribe::<T>()` registers into. A portal anchor
    /// has no meaning on a leaf — a leaf mounts no children — so it is ignored.
    fn bind_ref(mut self, handle: impl Into<super::ref_target::RefTarget>) -> Self {
        self.leaf().set_ref(handle);
        self
    }
}
