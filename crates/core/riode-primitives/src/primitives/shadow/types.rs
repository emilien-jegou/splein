use riode::foundation::BlendMode;
use riode::foundation::{Geo, Material, Outsets, Stage};
use riode::reactive::prop::{IntoProp, Prop};

use super::shadow_ext::{ShadowLayerExt, ShadowSpec};
use crate::foundation::{Color, FalloffCurve, LightEnvironment};

/// Which silhouette the shadow is cast from.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ShadowShape {
    #[default]
    Box,
    Alpha,
}

/// Where the shadow offset comes from.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ShadowOffset {
    Elevation,
    Explicit { offset_x: f32, offset_y: f32 },
}

/// One composited falloff layer inside a [`Shadow`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ShadowLayer {
    pub falloff: FalloffCurve,
    pub softness: f32,
    pub extent: f32,
    pub opacity: f32,
    pub offset: Option<(f32, f32)>,
}

/// Complete shadow specification: one shadow per node, internally layered.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub elevation: f32,
    pub color: Color,
    pub blend: BlendMode,
    pub shape: ShadowShape,
    pub offset: ShadowOffset,
    pub spread: f32,
    pub inset: bool,
    layers: Vec<ShadowLayer>,
}

pub trait IntoF32 {
    fn into_f32(self) -> f32;
}
impl IntoF32 for f32 {
    fn into_f32(self) -> f32 {
        self
    }
}
impl IntoF32 for f64 {
    fn into_f32(self) -> f32 {
        self as f32
    }
}
impl IntoF32 for i32 {
    fn into_f32(self) -> f32 {
        self as f32
    }
}
impl IntoF32 for u32 {
    fn into_f32(self) -> f32 {
        self as f32
    }
}
impl IntoF32 for usize {
    fn into_f32(self) -> f32 {
        self as f32
    }
}

pub trait IntoOffset {
    fn into_offset(self) -> (f32, f32);
}
impl<X: IntoF32, Y: IntoF32> IntoOffset for (X, Y) {
    fn into_offset(self) -> (f32, f32) {
        (self.0.into_f32(), self.1.into_f32())
    }
}

impl Shadow {
    /// Drop shadow constructor: `Shadow::drop((0, 16), 33, "#00000066")`.
    pub fn drop<O: IntoOffset, B: IntoF32, C: Into<Color>>(offset: O, blur: B, color: C) -> Self {
        let (ox, oy) = offset.into_offset();
        Self::web_like(ox, oy, blur.into_f32(), 0.0, color.into())
    }

    pub fn add_layer(mut self, offset_x: f32, offset_y: f32, blur: f32) -> Self {
        self.layers.push(ShadowLayer {
            falloff: FalloffCurve::Linear,
            softness: (blur * 0.5).max(0.0),
            extent: blur.max(0.0),
            opacity: 1.0,
            offset: Some((offset_x, offset_y)),
        });
        self
    }

    pub fn elevation(elevation: f32) -> Self {
        Self {
            elevation,
            color: Color::BLACK,
            blend: BlendMode::Multiply,
            shape: ShadowShape::Box,
            offset: ShadowOffset::Elevation,
            spread: 0.0,
            inset: false,
            layers: vec![ShadowLayer {
                falloff: FalloffCurve::EaseOut,
                softness: elevation * 0.75,
                extent: elevation * 2.0,
                opacity: 0.25,
                offset: None,
            }],
        }
    }

    pub fn web_like(offset_x: f32, offset_y: f32, blur: f32, spread: f32, color: Color) -> Self {
        Self {
            elevation: 0.0,
            color,
            blend: BlendMode::Normal,
            shape: ShadowShape::Box,
            offset: ShadowOffset::Explicit { offset_x, offset_y },
            spread,
            inset: false,
            layers: vec![ShadowLayer {
                falloff: FalloffCurve::Linear,
                softness: (blur * 0.5).max(0.0),
                extent: blur.max(0.0),
                opacity: 1.0,
                offset: None,
            }],
        }
    }

    pub fn layered(color: Color) -> Self {
        Self {
            elevation: 0.0,
            color,
            blend: BlendMode::Normal,
            shape: ShadowShape::Box,
            offset: ShadowOffset::Explicit {
                offset_x: 0.0,
                offset_y: 0.0,
            },
            spread: 0.0,
            inset: false,
            layers: Vec::new(),
        }
    }

    pub fn drops(mut self, layers: &[(f32, f32, f32)]) -> Self {
        for &(ox, oy, blur) in layers {
            self = self.add_layer(ox, oy, blur);
        }
        self
    }

    pub fn ease_out(mut self, softness: f32, extent: f32, opacity: f32) -> Self {
        self.layers.push(ShadowLayer {
            falloff: FalloffCurve::EaseOut,
            softness,
            extent,
            opacity,
            offset: None,
        });
        self
    }

    pub fn physical(mut self, softness: f32, extent: f32, opacity: f32) -> Self {
        self.layers.push(ShadowLayer {
            falloff: FalloffCurve::Physical,
            softness,
            extent,
            opacity,
            offset: None,
        });
        self
    }

    pub fn multiply(mut self) -> Self {
        self.blend = BlendMode::Multiply;
        self
    }

    pub fn multiply_if(mut self, on: bool) -> Self {
        self.blend = if on {
            BlendMode::Multiply
        } else {
            BlendMode::Normal
        };
        self
    }

    pub fn normal(mut self) -> Self {
        self.blend = BlendMode::Normal;
        self
    }

    pub fn blend(mut self, mode: BlendMode) -> Self {
        self.blend = mode;
        self
    }

    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    pub fn falloff(mut self, falloff: FalloffCurve) -> Self {
        for layer in &mut self.layers {
            layer.falloff = falloff;
        }
        self
    }

    pub fn alpha(mut self) -> Self {
        self.shape = ShadowShape::Alpha;
        self
    }

    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }

    pub fn inset_if(mut self, on: bool) -> Self {
        self.inset = on;
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }

    pub fn layers(&self) -> &[ShadowLayer] {
        &self.layers
    }

    pub fn resolve_offset(&self, light: &LightEnvironment) -> (f32, f32) {
        match self.offset {
            ShadowOffset::Elevation => light.offset_for(self.elevation),
            ShadowOffset::Explicit { offset_x, offset_y } => (offset_x, offset_y),
        }
    }

    pub fn layer_offset(&self, light: &LightEnvironment, layer: &ShadowLayer) -> (f32, f32) {
        layer.offset.unwrap_or_else(|| self.resolve_offset(light))
    }

    pub fn layer_pad(&self, layer: &ShadowLayer) -> f32 {
        self.spread + layer.extent.max(3.0 * layer.softness.max(0.5))
    }

    pub fn max_extent(&self) -> f32 {
        self.layers
            .iter()
            .map(|l| l.extent.max(l.softness))
            .fold(0.0, f32::max)
    }

    pub fn max_softness(&self) -> f32 {
        self.layers.iter().map(|l| l.softness).fold(0.0, f32::max)
    }
}

impl From<Shadow> for ShadowSpec {
    fn from(s: Shadow) -> Self {
        ShadowSpec {
            color: s.color,
            layers: s
                .layers
                .into_iter()
                .map(|l| ShadowLayerExt {
                    softness: l.softness,
                    extent: l.extent,
                    opacity: l.opacity,
                })
                .collect(),
            spread: s.spread,
            offset: match s.offset {
                ShadowOffset::Elevation => [0.0, 0.0],
                ShadowOffset::Explicit { offset_x, offset_y } => [offset_x, offset_y],
            },
            inset: s.inset,
            elevation: s.elevation,
        }
    }
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            layers: vec![],
            spread: 0.0,
            offset: ShadowOffset::Explicit {
                offset_x: 0.0,
                offset_y: 0.0,
            },
            inset: false,
            elevation: 0.0,
            blend: BlendMode::Normal,
            shape: ShadowShape::Box,
        }
    }
}

use std::str::FromStr;
impl FromStr for Shadow {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty".into());
        }
        let lower = s.to_lowercase();
        if lower == "none" {
            return Ok(Shadow::elevation(0.0));
        }
        let mut inset = false;
        let mut rest = lower.as_str();
        if rest.starts_with("inset ") {
            inset = true;
            rest = rest["inset ".len()..].trim();
        }
        if let Ok(e) = rest.parse::<f32>() {
            if e == 0.0 {
                return Ok(Shadow::elevation(0.0));
            }
            let mut sh = Shadow::elevation(e);
            if inset {
                sh = sh.inset();
            }
            return Ok(sh);
        }
        let parts: Vec<String> = rest
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .collect();
        if parts.is_empty() {
            return Err("bad".into());
        }
        let sh = match parts.as_slice() {
            [ox, oy, blur] => Shadow::web_like(
                ox.parse::<f32>().unwrap_or(0.0),
                oy.parse::<f32>().unwrap_or(0.0),
                blur.parse::<f32>().unwrap_or(0.0),
                0.0,
                Color::BLACK,
            ),
            [ox, oy, blur, spread] => {
                if let Ok(sp) = spread.parse::<f32>() {
                    Shadow::web_like(
                        ox.parse::<f32>().unwrap_or(0.0),
                        oy.parse::<f32>().unwrap_or(0.0),
                        blur.parse::<f32>().unwrap_or(0.0),
                        sp,
                        Color::BLACK,
                    )
                } else {
                    let c: Color = spread.as_str().into();
                    Shadow::web_like(
                        ox.parse::<f32>().unwrap_or(0.0),
                        oy.parse::<f32>().unwrap_or(0.0),
                        blur.parse::<f32>().unwrap_or(0.0),
                        0.0,
                        c,
                    )
                }
            }
            [ox, oy, blur, spread, color] => {
                if let Ok(sp) = spread.parse::<f32>() {
                    let c: Color = color.as_str().into();
                    Shadow::web_like(
                        ox.parse::<f32>().unwrap_or(0.0),
                        oy.parse::<f32>().unwrap_or(0.0),
                        blur.parse::<f32>().unwrap_or(0.0),
                        sp,
                        c,
                    )
                } else {
                    return Err("bad".into());
                }
            }
            _ => return Err("bad".into()),
        };
        if inset {
            Ok(sh.inset())
        } else {
            Ok(sh)
        }
    }
}

impl From<&str> for Shadow {
    fn from(s: &str) -> Self {
        Self::from_str(s).unwrap_or(Shadow::elevation(0.0))
    }
}

impl From<String> for Shadow {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

const SHADOW_STAGE_WGSL: &str = r#"
fn shadow_sd_round_box(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>) -> f32 {
    var radius = radii.x;
    if (p.x >= 0.0 && p.y >= 0.0) {
        radius = radii.z;
    } else if (p.x >= 0.0) {
        radius = radii.y;
    } else if (p.y >= 0.0) {
        radius = radii.w;
    }
    radius = clamp(radius, 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn shadow_accumulate_layer(
    point: vec2<f32>,
    half_size: vec2<f32>,
    radii: vec4<f32>,
    offset: vec4<f32>,
    details: vec4<f32>,
    current: f32,
    dpr: f32,
) -> f32 {
    let distance = shadow_sd_round_box(point - offset.xy * dpr, half_size, radii);
    let sigma = max(offset.z * dpr, 0.0);
    var layer_coverage = clamp(0.5 - distance, 0.0, 1.0);
    if (sigma > 0.0 && distance > 0.0) {
        layer_coverage = exp(-0.5 * distance * distance / (sigma * sigma));
    }
    let layer_alpha = clamp(layer_coverage * details.x, 0.0, 1.0);
    return layer_alpha + current * (1.0 - layer_alpha);
}

fn stage_apply(payload: ptr<function, FragmentPayload>, uniforms: ShadowUniforms) {
    if (uniforms.params.w > 0.5) {
        return;
    }
    let dpr = geo.dpr;
    let content_origin = vec2<f32>(geo.content_x, geo.content_y);
    let content_size = vec2<f32>(geo.content_width, geo.content_height);
    let center = content_origin + content_size * 0.5;
    let spread = uniforms.params.x * dpr;
    let half_size = max(content_size * 0.5 + vec2<f32>(spread), vec2<f32>(0.0));
    let radii = max(uniforms.radii * dpr + vec4<f32>(spread), vec4<f32>(0.0));
    var coverage = 0.0;
    let point = (*payload).pos - center;
    if (uniforms.params.y > 0.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[0], uniforms.layers[1], coverage, dpr);
    }
    if (uniforms.params.y > 1.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[2], uniforms.layers[3], coverage, dpr);
    }
    if (uniforms.params.y > 2.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[4], uniforms.layers[5], coverage, dpr);
    }
    if (uniforms.params.y > 3.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[6], uniforms.layers[7], coverage, dpr);
    }
    if (uniforms.params.y > 4.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[8], uniforms.layers[9], coverage, dpr);
    }
    if (uniforms.params.y > 5.0) {
        coverage = shadow_accumulate_layer(point, half_size, radii, uniforms.layers[10], uniforms.layers[11], coverage, dpr);
    }

    if (uniforms.params.z > 0.5) {
        let inside_distance = shadow_sd_round_box((*payload).pos - center, content_size * 0.5, uniforms.radii * dpr);
        let interior = clamp(0.5 - inside_distance, 0.0, 1.0);
        coverage = interior * (1.0 - coverage);
    }

    let alpha = clamp(coverage * uniforms.color.a, 0.0, 1.0);
    (*payload).color = vec4<f32>(uniforms.color.rgb * alpha, alpha);
}
"#;

const SHADOW_UNIFORM_BYTES: usize = 240;

impl Stage for Shadow {
    fn wgsl_source(&self) -> &'static str {
        SHADOW_STAGE_WGSL
    }

    fn uniform_size(&self) -> usize {
        SHADOW_UNIFORM_BYTES
    }

    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) {
        let mut values = [0.0f32; SHADOW_UNIFORM_BYTES / 4];
        let lin = self.color.to_linear();
        values[0..4].copy_from_slice(&[lin.r, lin.g, lin.b, lin.a]);
        values[4..8].copy_from_slice(&[
            self.spread,
            self.layers.len().min(6) as f32,
            if self.inset { 1.0 } else { 0.0 },
            if self.shape == ShadowShape::Alpha {
                1.0
            } else {
                0.0
            },
        ]);
        values[8..12].copy_from_slice(&geo.corners);
        for (index, layer) in self.layers.iter().take(6).enumerate() {
            let (offset_x, offset_y) = self.layer_offset(&LightEnvironment::DEFAULT, layer);
            let vector = 12 + index * 8;
            values[vector..vector + 4].copy_from_slice(&[
                offset_x,
                offset_y,
                layer.softness,
                layer.extent,
            ]);
            values[vector + 4..vector + 8].copy_from_slice(&[layer.opacity, 0.0, 0.0, 0.0]);
        }
        for (index, value) in values.iter().enumerate() {
            buffer[index * 4..(index + 1) * 4].copy_from_slice(&value.to_ne_bytes());
        }
    }

    fn requires_backdrop(&self) -> bool {
        false
    }

    fn outsets(&self, _geo: &Geo) -> Outsets {
        if self.inset || self.shape == ShadowShape::Alpha {
            return Outsets::ZERO;
        }
        self.layers
            .iter()
            .take(6)
            .fold(Outsets::ZERO, |outsets, layer| {
                let (dx, dy) = self.layer_offset(&LightEnvironment::DEFAULT, layer);
                let pad = (self.spread + layer.extent.max(3.0 * layer.softness.max(0.5))).max(0.0);
                outsets.max(Outsets {
                    left: pad - dx,
                    top: pad - dy,
                    right: pad + dx,
                    bottom: pad + dy,
                })
            })
    }
}

impl IntoProp<Material> for Shadow {
    fn into_prop(self) -> Prop<Material> {
        Prop::Static(Material::collect([self]))
    }
}
