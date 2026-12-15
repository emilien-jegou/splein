// Responsibility: Test-only paints and the WGSL validator the composition tests share.

#![cfg(test)]

use super::Fusion;
use riode_core::foundation::{
    Approximation, BlendMode, Chain, Geo, LayerPaint, Needs, Pass, Space,
};

/// A pass whose whole body is its inputs: the scheduler's decisions, without a shader.
///
/// Its uniform is one `vec4<f32>`, so a group's uniform block is 16 bytes per pass and the
/// bindings that follow it are at predictable indices.
pub(super) struct Probe {
    needs: Needs,
    space: Space,
    blend: BlendMode,
    approximations: &'static [Approximation],
}

const PROBE_WGSL: &str = "\nfn pass_apply(payload: ptr<function, FragmentPayload>, u: vec4<f32>) {\n    (*payload).color = u;\n}\n";

impl Probe {
    pub(super) fn plain() -> Self {
        Self {
            needs: Needs::NONE,
            space: Space::Linear,
            blend: BlendMode::Normal,
            approximations: &[],
        }
    }

    /// A pass that encodes inside its own body and says so.
    pub(super) fn encoding() -> Self {
        Self {
            approximations: &[Approximation::EncodedBody],
            ..Self::plain()
        }
    }

    pub(super) fn isolate() -> Self {
        Self {
            needs: Needs {
                isolate: true,
                ..Needs::NONE
            },
            ..Self::plain()
        }
    }

    pub(super) fn content() -> Self {
        Self {
            needs: Needs::CONTENT,
            ..Self::plain()
        }
    }

    pub(super) fn gamma() -> Self {
        Self {
            space: Space::Gamma,
            ..Self::plain()
        }
    }

    pub(super) fn landing(blend: BlendMode) -> Self {
        Self {
            blend,
            ..Self::plain()
        }
    }
}

impl Pass for Probe {
    fn body(&self) -> &'static str {
        PROBE_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}

    fn needs(&self) -> Needs {
        self.needs
    }

    fn space(&self) -> Space {
        self.space
    }

    fn blend_mode(&self) -> BlendMode {
        self.blend
    }

    fn approximations(&self) -> &'static [Approximation] {
        self.approximations
    }
}

pub(super) fn chain(passes: Vec<Probe>) -> Chain {
    Chain::from_boxes(
        passes
            .into_iter()
            .map(|pass| Box::new(pass) as Box<dyn Pass>)
            .collect(),
    )
}

pub(super) fn surface(passes: Vec<Probe>) -> LayerPaint {
    LayerPaint {
        surface: Some(chain(passes)),
        ..LayerPaint::default()
    }
}

pub(super) fn composite(passes: Vec<Probe>) -> LayerPaint {
    LayerPaint {
        composite: Some(chain(passes)),
        ..LayerPaint::default()
    }
}

/// Every group's module for one phase, in draw order.
pub(super) fn compose_all(paint: &LayerPaint, phase: super::GroupPhase) -> Vec<String> {
    (0..super::group_count(paint, phase, Fusion::Fused))
        .map(|group| {
            super::compose_group()
                .paint(paint)
                .phase(phase)
                .group(group)
                .fusion(Fusion::Fused)
                .call()
                .wgsl
        })
        .collect()
}

/// Parses and validates a composed module: the bindings, prologue and calls of a group must
/// belong to one shader, and only a real compiler settles that.
pub(super) fn validate(label: &str, wgsl: &str) {
    let module = naga::front::wgsl::parse_str(wgsl)
        .unwrap_or_else(|error| panic!("{label}: {}", error.emit_to_string(wgsl)));
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    if let Err(error) = validator.validate(&module) {
        panic!("{label}: {error:?}\n{wgsl}");
    }
}
