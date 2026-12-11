// Responsibility: The `glass` group setting: seven optical handles plus the backend
// selector that routes them to one of four independent optical models.

pub mod baseline;
pub mod verbatim;

use riode_core::foundation::{Approximation, Geo, Needs, Outsets, Pass, Reach};
use riode_core::impl_chain_group_prop;
use riode_prop_macros::ViewProps;

/// Which optical model resolves the seven handles.
///
/// The two are not interchangeable: each is an independent optical model, and the
/// same handle means what that model's own parameter means. They share the layer
/// pipeline, the backdrop snapshot and the composite, and nothing else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassBackend {
    /// The baseline: the Flutter `figma_glass` 0.1.3 port, with the bevel slope
    /// and Snell deviation of a superellipse height field.
    #[default]
    Baseline,
    /// One exponential-decay lens over one sharp backdrop sample, transcribed
    /// from a `shaders/glass/refract.wgsl` implementation: refraction only, with
    /// no blur, tint, saturation, tone curve or rim.
    Verbatim,
}

/// Glass controls. Builder defaults match the Flutter package defaults.
#[derive(Clone, Copy, Debug, PartialEq, bon::Builder)]
pub struct Glass {
    /// The light's direction, in degrees: 0° is directly above the shape, positive
    /// turns clockwise, so -45° is the conventional top-left key.
    #[builder(default = -45.0)]
    pub light_angle: f32,
    /// How strongly the rim light and the surface sheen are drawn, 0..1 (Figma's
    /// 0..100 %). It scales the light the surface adds; it does not touch the
    /// backdrop's own brightness.
    #[builder(default = 0.8)]
    pub light_intensity: f32,
    /// How hard the edge bends what is behind it, 0..100: the peak displacement,
    /// in the verbatim reference's terms (`(2.49 · band + 10) · v/100` logical px,
    /// where `band` is `depth`'s share of the inradius). 0 is flat.
    #[builder(default = 0.0)]
    pub refraction: f32,
    /// How far inside the edge the bevel and the warp reach, as a percentage of the
    /// inradius (half the short side), so the same value bands the same *share* of
    /// a tile and of a panel. 100 % is the whole inradius, which is the widest band
    /// a shape can hold. It is the band's width, not its intensity: `refraction`
    /// sets the strength, `depth` sets how far in it acts.
    #[builder(default = 20.0)]
    pub depth: f32,
    /// RGB dispersion in Figma's 0..100 range.
    #[builder(default = 0.0)]
    pub dispersion: f32,
    /// Frost blur amount in Figma's 0..100 range.
    #[builder(default = 4.0)]
    pub frost: f32,
    /// How hard the band splits about each edge's midpoint, 0..100.
    ///
    /// The tangential displacement is the distance along the edge from its own
    /// midpoint, so it vanishes at the middle and grows toward the corners: an
    /// element sitting dead centre on an edge is stretched to both sides, and the
    /// band is read as four quadrants rather than as one ring. 0 leaves the warp
    /// purely radial.
    #[builder(default = 0.0)]
    pub splay: f32,
    /// Which optical model resolves the handles above.
    #[builder(default)]
    pub backend: GlassBackend,
}

impl Glass {
    /// The peak displacement `refraction` asks for, in logical px, stated in the
    /// verbatim reference's own terms: its lens moves `|lens_strength| * band`
    /// just inside the outline and `lens_edge` on it, so the peak is
    /// `(|lens_strength| * band + lens_edge) * refraction`; at `depth: 48` on an
    /// 84 px tile that is a 20 px band and 36 px of peak travel at `refraction: 60`.
    ///
    /// Every backend is rescaled to this, so `refraction` is one quantity across
    /// the four and a difference between columns is a difference in the optical
    /// model rather than in the gauge. It is a handle translation, not a shared
    /// optical term: no backend reads another's profile, direction or rim.
    fn peak_displacement(&self, geo: &Geo) -> f32 {
        let band = self.band(geo);
        let peak = (verbatim::LENS_STRENGTH.abs() * band + verbatim::LENS_EDGE)
            * (self.refraction.clamp(0.0, 100.0) / 100.0);
        peak.max(0.0)
    }

    /// The band's width in logical px.
    ///
    /// `depth` is a percentage of the inradius — half the short side — which is also
    /// the widest band a shape can hold, so the whole handle range is reachable and
    /// nothing is silently clamped.
    fn band(&self, geo: &Geo) -> f32 {
        geo.half_min() * (self.depth.clamp(0.0, 100.0) / 100.0)
    }

    /// `own` rescaled so that it lands on `peak_displacement`. Guarded so that a
    /// zero travel — no refraction, or a degenerate shape — scales by one.
    fn scale_to_peak(&self, geo: &Geo, own: f32) -> f32 {
        if own.abs() <= 1e-4 {
            1.0
        } else {
            self.peak_displacement(geo) / own
        }
    }

    /// The furthest a `splay` can carry a sample sideways, in logical px: the span
    /// times the larger half extent, at full splay.
    fn splay_reach(&self, geo: &Geo) -> f32 {
        let span = match self.backend {
            GlassBackend::Baseline => baseline::SPLAY_SPAN,
            GlassBackend::Verbatim => return 0.0,
        };
        geo.size[0].max(geo.size[1]) * 0.5 * span * (self.splay.clamp(0.0, 100.0) / 100.0)
    }

    /// The widest outward tap this backend's frost kernel makes, in logical px.
    fn frost_reach(&self) -> f32 {
        let frost = self.frost.clamp(0.0, 100.0);
        match self.backend {
            // The frost samples the capture pyramid at `frost * 0.35` device px, so its
            // footprint at one sigma is about three of them: `frost * 1.05` logical px.
            GlassBackend::Baseline => frost * 1.05,
            GlassBackend::Verbatim => 0.0,
        }
    }
}

impl Pass for Glass {
    fn body(&self) -> &'static str {
        match self.backend {
            GlassBackend::Baseline => baseline::WGSL,
            GlassBackend::Verbatim => verbatim::WGSL,
        }
    }

    fn param_lanes(&self) -> usize {
        match self.backend {
            GlassBackend::Baseline => baseline::PARAM_LANES,
            GlassBackend::Verbatim => verbatim::PARAM_LANES,
        }
    }

    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        match self.backend {
            GlassBackend::Baseline => baseline::write(self, geo, lanes),
            GlassBackend::Verbatim => verbatim::write(self, geo, lanes),
        }
    }

    /// The lens reads the capture frosted by its frost radius, and reaches
    /// `peak_displacement + frost_reach + 1` beyond its own box: the peak displacement plus
    /// the frost's footprint plus one antialiased pixel, so nothing samples an unwritten
    /// texel.
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    /// The baseline's sheen, rim and stroke were fitted on encoded values, so its body
    /// encodes the samples, mixes there, and decodes before it returns. Only that region is
    /// encoded — the Fresnel attenuation before it and the composite after it are linear — so
    /// this is not `Space::Gamma`, which would wrap the whole group. Declaring it is what a
    /// trace of the effect says out loud.
    fn approximations(&self) -> &'static [Approximation] {
        match self.backend {
            GlassBackend::Baseline => &[
                Approximation::EncodedBody,
                // The lens's footprint is an ellipse: the refraction compresses along the
                // silhouette's normal while the splay stretches along its tangent, and a
                // Gaussian pyramid has no elliptical tap. `backdrop_footprint` truncates it to
                // taps along the major axis (II.7.2).
                Approximation::AnisotropicEllipse,
            ],
            GlassBackend::Verbatim => &[],
        }
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        self.frost_reach()
    }

    /// Every displacement the body writes, summed: the lens's peak travel, the frost kernel's
    /// footprint, and the splay's sideways carry. All three move a sample, so all three widen the
    /// capture; leaving one out clamps the tap that asks for it, and the pass reads its own edge
    /// outward instead of the backdrop — which is what a wide splay looks like when it is missing.
    fn reach(&self, geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(
            self.peak_displacement(geo) + self.frost_reach() + self.splay_reach(geo) + 1.0,
        ))
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod reach_tests;

#[derive(Clone, Copy, Debug, PartialEq, ViewProps)]
#[prop(name = glass, order = 600, ctor = new, args = Glass)]
pub struct GlassProp(Glass);

impl GlassProp {
    pub fn new(settings: Glass) -> Self {
        Self(settings)
    }
}

impl_chain_group_prop!(GlassProp, composite);

/// Field shorthand for [`Glass`]: the `glass={{ … }}` of a view, written with the type that
/// owns it.
///
/// `view!` lowers `glass={{ frost: 20.0, backend: Verbatim }}` to this macro, which is why
/// nothing outside this module has to know what the settings are called. The arms are the
/// settings, so a misspelled one is a missing builder method, and a renamed one is edited
/// here.
///
/// `backend` takes a variant name (`Baseline`, `Verbatim`); a computed backend is the one
/// thing the shorthand cannot express, and takes the long form
/// (`glass={Glass::builder().backend(b).build()}`).
///
/// The aliases are the names the references use — Flutter's `angle`, and the `sheen` /
/// `light` spellings of the same intensity — kept because a port should read like its source.
#[macro_export]
macro_rules! glass_shorthand {
    // The muncher first: `macro_rules` takes arms in order, so a catch-all entry arm placed
    // above these would swallow the `@fields` calls and recurse until the limit.
    (@fields [$builder:expr] , @done) => { $builder.build() };
    (@fields [$builder:expr] @done) => { $builder.build() };
    (@fields [$builder:expr] backend: $variant:ident , $($rest:tt)*) => {
        $crate::glass_shorthand!(@fields
            [$builder.backend($crate::primitives::glass::GlassBackend::$variant)]
            $($rest)*)
    };
    (@fields [$builder:expr] angle: $value:expr , $($rest:tt)*) => {
        $crate::glass_shorthand!(@fields [$builder.light_angle($value as f32)] $($rest)*)
    };
    (@fields [$builder:expr] light: $value:expr , $($rest:tt)*) => {
        $crate::glass_shorthand!(@fields [$builder.light_intensity($value as f32)] $($rest)*)
    };
    (@fields [$builder:expr] sheen: $value:expr , $($rest:tt)*) => {
        $crate::glass_shorthand!(@fields [$builder.light_intensity($value as f32)] $($rest)*)
    };
    (@fields [$builder:expr] $setting:ident: $value:expr , $($rest:tt)*) => {
        $crate::glass_shorthand!(@fields [$builder.$setting($value as f32)] $($rest)*)
    };
    ($($fields:tt)*) => {
        $crate::__private::Prop::Static(
            $crate::glass_shorthand!(@fields [$crate::primitives::glass::Glass::builder()] $($fields)* , @done)
        )
    };
}
