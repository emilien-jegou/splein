// Responsibility: The bundle of phase-ordered paint attached to a node.

use crate::foundation::{invalidation, Chain, Geo, Invalidation, Outsets, ShapeContainer};
use std::fmt;

/// What a node paints, grouped by when each phase runs in the layer cycle.
///
/// Four of the five phases hold the same [`Chain`] type: `underlay`, `surface`,
/// `after_children` and `composite` differ only in *when* they run, not in what they are. A
/// chain that reads the parent capture is a chain whose passes declare
/// [`Needs::backdrop`](crate::foundation::Needs), wherever it lives.
///
/// Equality is identity of the shared chains (each field compares by `Arc` pointer), so a
/// `LayerPaint` compares and clones as cheaply as its parts did.
#[derive(Clone, Default, PartialEq)]
pub struct LayerPaint {
    /// Drawn before the node's surface and children (e.g. a shadow).
    pub underlay: Option<Chain>,
    /// The node's own shape and the clips it defines.
    pub shape: Option<ShapeContainer>,
    /// The node's own surface material.
    pub surface: Option<Chain>,
    /// Drawn after the node's children, within its isolated layer.
    pub after_children: Option<Chain>,
    /// Runs when the isolated layer is composited: the place for what the node can only
    /// know once its own content exists.
    pub composite: Option<Chain>,
    /// How many texels per device pixel this node's own layer is materialised at, when it is
    /// isolated (II.7.4).
    ///
    /// `0.0` — the default — means the frame's, i.e. one texel per device pixel. Below 1 the
    /// node renders into a smaller target and the composite reconstructs it; above 1 it is
    /// supersampled. This is a declaration the *renderer* honours or refuses: a node whose
    /// composite is a chain, or whose landing blend is not normal, currently keeps device
    /// resolution, and says so in the trace.
    ///
    /// It is a resolution request, not a hint to blur: the reconstruction filter is the engine's
    /// (a bilinear tap at these ratios, see II.7.5), and a node at anything other than `1.0`
    /// declares [`Approximation::ScaledNode`](crate::foundation::Approximation::ScaledNode).
    pub resolution: f32,
    /// What a read that lands outside this node's capture means (II.10.1).
    ///
    /// The composite's backdrop reads are clamped to the capture's edge by default, which smears
    /// its last column outward. A paint whose kernel reaches past its own box — a frost, a lens
    /// that pulls the surroundings in — can say otherwise here. It is a *declaration*: the renderer
    /// honours it wherever the read goes through the composed prelude, which is every capture read
    /// there is, so nowhere silently keeps the old policy.
    pub boundary: crate::foundation::Boundary,
    /// Coverage that multiplies this bundle's alpha when it lands (II.10.2).
    ///
    /// Evaluated in the same fragment as the paint, so it costs no pass and no target: the
    /// composite phase applies it to the layer's whole content, and the surface phase to what
    /// the node itself paints. `None` — the default — is no mask.
    pub mask: Option<crate::foundation::Mask>,
}

impl LayerPaint {
    /// How far the bundle paints beyond its node box, per edge.
    ///
    /// Every phase is folded through the same [`Reach::outset`](crate::foundation::Reach)
    /// contract, `composite` included: a composite pass that paints 26 px outward needs the
    /// paint box grown by 26 px, or it draws shadow into a clip that is too small and loses
    /// the other three edges. Sampling reach (`Reach::inset`) is *not* paint: it bounds the
    /// backdrop capture, and growing the silhouette by it would enlarge the effect.
    ///
    /// The shape slot counts, and it counts against the geo *it resolves* — the same answer
    /// [`Self::sampling_insets`] gives. A shape pass can paint outward (`shape={ShapeContainer::
    /// new(Stroke::new(8.0, …))}` is the typed door), and a slot that reaches in one fold and not
    /// the other is a band clipped off by the layer region, the draw quad and the damage rect at
    /// once. The mask is coverage that only multiplies alpha, so it adds no geometry.
    pub fn outsets(&self, geo: &Geo) -> Outsets {
        let geo = self.resolve_shape_geo(*geo);
        self.reaches(&geo).0
    }

    /// The two reaches of this bundle, per edge, folded over the same phases: `(outset, inset)`.
    ///
    /// One fold because the two questions are asked of the same set of passes, and because the
    /// answer to "which slots count" has to be one answer. A phase that reaches in one direction
    /// and is missing from the other is a declaration the renderer then ignores.
    fn reaches(&self, geo: &Geo) -> (Outsets, Outsets) {
        let chains = self.chains().fold(
            (Outsets::ZERO, Outsets::ZERO),
            |(outsets, insets), chain| {
                let reach = chain.reach(geo);
                (outsets.max(reach.outset), insets.max(reach.inset))
            },
        );
        let shape = self.shape.as_ref().map_or((Outsets::ZERO, Outsets::ZERO), |shape| {
            shape
                .passes()
                .iter()
                .fold((Outsets::ZERO, Outsets::ZERO), |(outsets, insets), pass| {
                    let reach = pass.reach(geo);
                    (outsets.max(reach.outset), insets.max(reach.inset))
                })
        });
        (chains.0.max(shape.0), chains.1.max(shape.1))
    }

    /// How far past its own box the bundle's passes *sample*, per edge.
    ///
    /// The mirror of [`Self::outsets`]: that one is how far the layer paints, this one is how far
    /// it reads. It is what decides the region a change elsewhere in the backdrop can reach — a
    /// pass that samples 40 px outward makes the layer depend on backdrop 40 px outside its box,
    /// so a change there has to repaint the layer even though the layer's own box never moved.
    ///
    /// Shape passes count too: [`Self::reads_backdrop`] asks them the same question, so a backdrop
    /// reader that lives in the shape phase contributes the same dependency.
    pub fn sampling_insets(&self, geo: &Geo) -> Outsets {
        let geo = self.resolve_shape_geo(*geo);
        let (_, insets) = self.reaches(&geo);
        let mask = self
            .mask
            .as_ref()
            .map_or(Outsets::ZERO, |mask| mask.sampling_insets(&geo));
        insets.max(mask)
    }

    /// The resolution this node's own layer is materialised at, `1.0` when unspecified.
    ///
    /// See [`Self::resolution`]: the field is `0.0` by default so that every existing literal
    /// keeps meaning device resolution without being rewritten.
    pub fn resolution(&self) -> f32 {
        if self.resolution.is_finite() && self.resolution > 0.0 {
            self.resolution
        } else {
            1.0
        }
    }

    /// Whether this bundle asks for anything but one texel per device pixel.
    pub fn declares_resolution(&self) -> bool {
        self.resolution() != 1.0
    }

    /// Every colour chain the bundle holds, in phase order.
    pub fn chains(&self) -> impl Iterator<Item = &Chain> {
        self.underlay
            .iter()
            .chain(self.surface.iter())
            .chain(self.after_children.iter())
            .chain(self.composite.iter())
    }

    pub fn resolve_shape_geo(&self, mut geo: Geo) -> Geo {
        if let Some(shape) = self.shape.as_ref() {
            shape.resolve_geo(&mut geo);
        }
        geo
    }

    /// The silhouette this bundle gives replaced content occupying `bounds`, if it is one worth
    /// stating.
    ///
    /// An image has no paint of its own to shape — the CSS story is that a radius clips the
    /// replaced box — and the engine draws one as a single textured quad, which knows nothing
    /// about corners. This hands the quad the resolved shape instead: the box it is cut against,
    /// the per-corner radii and the superellipse exponent. One statement covers a circle, a
    /// squircle and four different corners, because all three are the same SDF once resolved —
    /// which is why the cut reads [`Self::resolve_shape_geo`] rather than asking what shape
    /// class is in the slot.
    ///
    /// `None` when the bundle states no shape, or states a plain rectangle: a cut that cuts
    /// nothing is a quad's worth of attributes spent on arithmetic that always returns 1.
    pub fn image_cut(&self, bounds: crate::foundation::ResolvedRect) -> Option<ImageCut> {
        self.shape.as_ref()?;
        let geo = self.resolve_shape_geo(Geo::new([bounds.width, bounds.height],
            [0.0; 4],
            0.0,
        ));
        let flat = geo.corners.iter().all(|r| *r <= 0.0);
        if flat && geo.exponent <= 2.0 {
            return None;
        }
        Some(ImageCut {
            box_rect: bounds,
            corners: geo.corners,
            exponent: geo.exponent.max(2.0),
        })
    }

    /// Whether any chain carries paint at all.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.shape.as_ref().is_none_or(|s| s.is_empty())
            && self.chains().all(Chain::is_empty)
    }

    /// Whether any phase samples the parent capture.
    ///
    /// A backdrop-reading layer must be rebuilt over its whole extent on partial-repaint
    /// frames: its source is the parent target, which is only populated inside the current
    /// repaint clip.
    pub fn reads_backdrop(&self) -> bool {
        let shape = self
            .shape
            .as_ref()
            .is_some_and(|s| s.passes().iter().any(|st| st.needs().backdrop.is_some()));
        let mask = self
            .mask
            .as_ref()
            .is_some_and(|mask| mask.needs_capture());
        shape || mask || self.chains().any(Chain::reads_backdrop)
    }

    /// Whether anything in this bundle reads the layer's own content, or the content of a group it
    /// closes off.
    ///
    /// A layer is an *intermediate*: its body writes a content target and the composite reads it, so
    /// a reader that asks for content at a distance from the fragment it writes needs that
    /// intermediate populated beyond the fragment. This is the question a renderer has to ask before
    /// it bounds a layer's body by a damage scissor, and it is answered by the passes' `needs` rather
    /// than by their declared reach, which is a distance and can be forgotten.
    pub fn reads_content(&self) -> bool {
        let shape = self.shape.as_ref().is_some_and(|shape| {
            shape.passes().iter().any(|stage| {
                let needs = stage.needs();
                needs.content || needs.isolate
            })
        });
        let mask = self.mask.as_ref().is_some_and(|mask| mask.needs().content);
        shape || mask || self.chains().any(Chain::reads_content)
    }

    /// Whether the bundle's own semantics demand offscreen isolation.
    ///
    /// Presence alone is not isolation. A plain chain — shapes, fills, premultiplied
    /// compositions — produces pixels equivalent to a layer stamped over transparent and
    /// composited back, so it paints directly into its parent pass. Isolation is forced only
    /// when a pass needs a texture that does not exist in the parent pass: the parent capture,
    /// the layer's own content, the group's own accumulated colour, or a non-normal blend.
    ///
    /// Nor is a *composite* chain isolation by itself. It used to be — the test was `!is_empty()`,
    /// so the value was never consulted and `opacity=1.0` isolated exactly like `opacity=0.4` — and
    /// the cost of that was a layer pair and an effect draw per node for a multiply by one. The
    /// chain now has to say something: a composite whose passes are all the identity lands what
    /// painting in the parent pass would have landed, so it opens nothing. The overlap question —
    /// group alpha is not per-leaf alpha wherever a subtree overlaps itself — is untouched here,
    /// because a chain that is *not* the identity still isolates, which is the only case where it
    /// arises.
    #[inline(always)]
    pub fn requires_isolation(&self) -> bool {
        self.composite
            .as_ref()
            .is_some_and(|e| !e.is_empty() && !e.is_identity())
            || self.chains().any(Chain::requires_isolation)
    }

    /// Identity of every phase chain, for cross-frame cache keys.
    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.underlay == other.underlay
            && self.shape == other.shape
            && self.surface == other.surface
            && self.after_children == other.after_children
            && self.composite == other.composite
            && self.mask == other.mask
    }

    /// The classes of input that can invalidate this bundle's output.
    ///
    /// The union over every phase, shape passes included, because a cache that keeps what the
    /// bundle drew has to re-check whatever any phase of it reads — a shadow in `surface` that
    /// samples 26 px out makes the whole bundle depend on those 26 px. Deriving it here rather
    /// than at the cache site is what lets a new pass, or a new phase, arrive without the cache
    /// being edited.
    pub fn invalidation(&self) -> Invalidation {
        let chains = self
            .chains()
            .fold(Invalidation::OWN, |classes, chain| {
                classes.union(chain.invalidation())
            });
        let shape = self.shape.as_ref().map_or(Invalidation::NONE, |shape| {
            shape.passes().iter().fold(Invalidation::NONE, |classes, pass| {
                classes.union(invalidation::of_pass(&**pass))
            })
        });
        chains.union(shape)
    }
}

impl fmt::Debug for LayerPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayerPaint")
            .field("shape", &self.shape)
            .field("underlay", &self.underlay)
            .field("surface", &self.surface)
            .field("after_children", &self.after_children)
            .field("composite", &self.composite)
            .field("mask", &self.mask)
            .finish()
    }
}

/// The silhouette replaced content is cut to, resolved out of a [`LayerPaint`].
///
/// Stated in the box's own logical pixels, so it survives every transform the renderer applies:
/// a rotation turns the quad, not the coordinates the SDF is written in. The renderer scales
/// nothing — it interpolates the local position along the quad and evaluates the shape there,
/// which is why a scaled or rotated image is cut exactly as an upright one is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageCut {
    /// The node's own box: the rect the radii are stated against, and the region the pixels
    /// outside of which are not the image's.
    pub box_rect: crate::foundation::ResolvedRect,
    /// Resolved corner radii `(tl, tr, br, bl)`, logical px.
    pub corners: [f32; 4],
    /// Superellipse exponent: `2.0` is circular corners, `4.0` a squircle.
    pub exponent: f32,
}
