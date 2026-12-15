// Responsibility: Pins §3's per-port pass lists as schedulable specs and checks what the
// scheduler makes of them.

//! Roadmap §3 states each upstream implementation as a list of passes: what each one needs,
//! which space it is written in, how it blends and how far it reaches. Those lists are the
//! acceptance criteria for the ports, so they live here as executable data rather than as a
//! table in a markdown file. A chain built from them goes through the real scheduler, and the
//! assertions below are what §3 claims the scheduler does with it.

use riode::foundation::{BlendMode, Chain, Geo, LayerPaint, Needs, Outsets, Pass, Reach, Space};
use riode_engine_wgpu::compose::{compose_group, group_count, Fusion, GroupPhase};

/// One pass of §3, with the whole contract a reference imposes on it.
#[derive(Clone, Copy)]
struct SpecPass {
    needs: Needs,
    space: Space,
    blend: BlendMode,
    reach: Reach,
}

impl SpecPass {
    fn new(needs: Needs, space: Space, blend: BlendMode, reach: Reach) -> Self {
        Self {
            needs,
            space,
            blend,
            reach,
        }
    }

    fn backdrop() -> Self {
        Self::new(
            Needs::backdrop(true),
            Space::Gamma,
            BlendMode::Normal,
            Reach::ZERO,
        )
    }

    fn sampling(inset: f32) -> Self {
        Self::new(
            Needs::backdrop(true),
            Space::Gamma,
            BlendMode::Normal,
            Reach::sampling(Outsets::all(inset)),
        )
    }

    fn painting(outset: f32) -> Self {
        Self::new(
            Needs::NONE,
            Space::Gamma,
            BlendMode::Normal,
            Reach::painting(Outsets::all(outset)),
        )
    }
}

impl Pass for SpecPass {
    fn body(&self) -> &'static str {
        "fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n"
    }

    fn param_lanes(&self) -> usize {
        0
    }

    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}

    fn needs(&self) -> Needs {
        self.needs
    }

    fn space(&self) -> Space {
        self.space
    }

    fn blend_mode(&self) -> BlendMode {
        self.blend
    }

    fn reach(&self, _geo: &Geo) -> Reach {
        self.reach
    }
}

fn port(specs: &[SpecPass]) -> LayerPaint {
    LayerPaint {
        composite: Some(Chain::from_boxes(
            specs
                .iter()
                .map(|spec| Box::new(*spec) as Box<dyn Pass>)
                .collect(),
        )),
        ..LayerPaint::default()
    }
}

/// AndroidLiquidGlass: vibrancy, lens, highlight.
fn android() -> Vec<SpecPass> {
    vec![
        SpecPass::backdrop(),
        SpecPass::new(
            Needs {
                content: true,
                ..Needs::backdrop(true)
            },
            Space::Gamma,
            BlendMode::Normal,
            // `refractionAmount + 8`, at the catalog's `frac = 0.2` on a 200 px card.
            Reach::sampling(Outsets::all(48.0)),
        ),
        SpecPass::new(
            Needs::CONTENT,
            Space::Linear,
            BlendMode::Additive,
            Reach::painting(Outsets::all(0.5)),
        ),
    ]
}

/// LiquidGlassKit: the host's capture blur and the Snell lens.
fn kit() -> Vec<SpecPass> {
    vec![
        SpecPass::backdrop(),
        SpecPass::new(
            Needs::CONTENT,
            Space::Gamma,
            BlendMode::Normal,
            Reach::sampling(Outsets::all(79.0)),
        ),
    ]
}

/// React Native 26: face, edge bleed, rim glint, shadow.
fn rn26() -> Vec<SpecPass> {
    vec![
        SpecPass::sampling(40.0),
        SpecPass::sampling(32.0),
        SpecPass::new(
            Needs::NONE,
            Space::Gamma,
            BlendMode::Additive,
            Reach::painting(Outsets::all(2.0)),
        ),
        SpecPass::painting(26.0),
    ]
}

/// React Native 27: shadow, key fill, face, blur fill, bleed.
fn rn27() -> Vec<SpecPass> {
    vec![
        SpecPass::painting(30.0),
        SpecPass::new(Needs::NONE, Space::Gamma, BlendMode::Additive, Reach::ZERO),
        SpecPass::new(
            Needs {
                content: true,
                ..Needs::backdrop(true)
            },
            Space::Gamma,
            BlendMode::Normal,
            Reach::sampling(Outsets::all(20.0)),
        ),
        SpecPass::sampling(48.0),
        SpecPass::sampling(32.0),
    ]
}

/// The pass counts §3 states, and what the scheduler makes of each list.
///
/// A capture is a texture that already exists, so sampling one never closes a group, and none
/// of the four declares `Needs::isolate`: the whole of a port is one draw *per space it uses*.
/// Android is the only one that uses two — its highlight is linear where the lens is gamma —
/// so it is two draws, and the other three are one.
#[test]
fn each_port_fuses_into_the_groups_its_list_implies() {
    for (name, specs, passes, groups) in [
        ("android", android(), 3, 2),
        ("kit", kit(), 2, 1),
        ("rn26", rn26(), 4, 1),
        ("rn27", rn27(), 5, 1),
    ] {
        assert_eq!(specs.len(), passes, "{name}: §3's pass count");
        let paint = port(&specs);
        assert_eq!(
            group_count(&paint, GroupPhase::Composite, Fusion::Fused),
            groups,
            "{name}: {passes} passes are {groups} draw(s)"
        );
        assert!(
            compose_group()
                .paint(&paint)
                .phase(GroupPhase::Composite)
                .group(0)
                .fusion(Fusion::Fused)
                .call()
                .needs_capture,
            "{name}: the chain samples its capture"
        );
    }
}

/// A `Space` change is a real boundary, and the only one Android declares.
#[test]
fn android_splits_only_because_the_highlight_is_linear() {
    let mut specs = android();
    for pass in &mut specs {
        pass.space = Space::Gamma;
    }
    assert_eq!(
        group_count(&port(&specs), GroupPhase::Composite, Fusion::Fused),
        1
    );
    assert_eq!(
        group_count(&port(&android()), GroupPhase::Composite, Fusion::Fused),
        2,
        "the additive highlight is written in linear light"
    );
    // ... and the two groups are what makes the second one read the first one's output.
    let composed = compose_group()
        .paint(&port(&android()))
        .phase(GroupPhase::Composite)
        .group(1)
        .fusion(Fusion::Fused)
        .call();
    assert!(composed.wgsl.contains("accumulated_tex"));
}

/// §3's reach column: what a chain paints outward is the union of its painting passes.
#[test]
fn port_outsets_come_from_the_painting_passes() {
    let geo = Geo::new([200.0, 120.0], [18.0; 4], 0.0);
    for (name, paint, expected) in [
        ("android", port(&android()), 0.5),
        ("kit", port(&kit()), 0.0),
        ("rn26", port(&rn26()), 26.0),
        ("rn27", port(&rn27()), 30.0),
    ] {
        let outsets = paint.outsets(&geo);
        assert_eq!(
            outsets,
            Outsets::all(expected),
            "{name}: painting reach is not sampling reach"
        );
    }
}
