// Responsibility: The ports under measurement, and the wrapper that reruns one at any reach.

use riode::foundation::{BlendMode, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach};
use riode_primitives::foundation::body_of;
use riode_primitives::primitives::glass::{Glass, GlassBackend};
use std::rc::Rc;

use super::scene::Card;

/// A port with its declared reach replaced, so one shader can be run at many reaches.
pub(super) struct Tuned<P: Pass> {
    inner: P,
    inset: f32,
}

impl<P: Pass> Pass for Tuned<P> {
    fn own_body(&self) -> Option<&'static str> {
        Some(body_of(&self.inner))
    }

    fn uniform_size(&self) -> usize {
        self.inner.uniform_size()
    }

    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) {
        self.inner.write_uniforms(geo, buffer);
    }

    fn needs(&self) -> Needs {
        self.inner.needs()
    }

    fn blend_mode(&self) -> BlendMode {
        self.inner.blend_mode()
    }

    fn backdrop_sigma(&self, geo: &Geo) -> f32 {
        self.inner.backdrop_sigma(geo)
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(self.inset))
    }
}

/// The harness' own proof of sensitivity: one sharp tap, [`TAP`] px to the right.
pub(super) struct Tap;

pub(super) const TAP: f32 = 20.0;

const TAP_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>) {
    let at = (*payload).pos + vec2<f32>(20.0, 0.0);
    let px = textureSampleLevel(backdrop_tex, pass_sampler, capture_uv(at), 0.0);
    (*payload).color = vec4<f32>(px.rgb, 1.0);
}
"#;

impl Pass for Tap {
    fn own_body(&self) -> Option<&'static str> {
        Some(TAP_WGSL)
    }
    fn uniform_size(&self) -> usize {
        0
    }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(TAP))
    }
}

/// A port: how to wear it at a reach, and the reach it declares on a given card.
pub(super) struct Port {
    pub name: &'static str,
    /// The slack the port carried when it was last measured, per `CARDS` entry: `declared -
    /// needs`. Recorded rather than asserted away, because a port that starts reading less than
    /// it declares pays for a capture and a level chain it never samples.
    pub slack: [f32; 2],
    pub declared: Box<dyn Fn(Card) -> f32>,
    pub paint: Box<dyn Fn(f32) -> LayerPaint>,
}

impl Port {
    pub(super) fn of<P: Pass + 'static>(
        name: &'static str,
        slack: [f32; 2],
        make: impl Fn() -> P + 'static,
    ) -> Self {
        let make = Rc::new(make);
        let for_declared = make.clone();
        Self {
            name,
            slack,
            declared: Box::new(move |card| declared_reach(&for_declared(), card)),
            paint: Box::new(move |inset| LayerPaint {
                composite: Some(Chain::from_boxes(vec![Box::new(Tuned {
                    inner: make(),
                    inset,
                })])),
                ..LayerPaint::default()
            }),
        }
    }
}

/// A port's own reach, resolved against the card it is measured on.
pub(super) fn declared_reach(port: &dyn Pass, card: Card) -> f32 {
    port.reach(&card.geo()).inset.largest()
}

pub(super) fn glass(frost: f32, backend: GlassBackend) -> Glass {
    Glass::builder()
        .backend(backend)
        .refraction(60.0)
        .depth(48.0)
        .dispersion(30.0)
        .frost(frost)
        .splay(0.0)
        .build()
}
