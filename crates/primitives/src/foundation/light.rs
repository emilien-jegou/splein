// Single responsibility: global lighting direction for shadow stages, and the channel that declares it.
//
// Shader-side notion: lives here now, `riode` no longer carries lighting.

use riode_core::reactive::context::Ctx;

/// The declared light every elevation shadow in a subtree resolves against.
///
/// A direction belongs to a scene, not to one box, so it is a provider's business: declare it once
/// and every elevation shadow below reads it.
///
/// ```ignore
/// let env = cx.signal(LightEnvironment::from_angles(120.0, 30.0));
/// group().provider(Data::live(env)).child(card_with_elevation_shadow)
/// ```
///
/// The read happens where the framework already resolves a context prop — during the node's own
/// evaluation — so a nearer declaration wins and a changing one re-resolves the shadows under it.
/// With nothing declared, [`LightEnvironment::DEFAULT`] answers and no shadow pays for the channel.
/// The channel is the payload type, so nothing has to be declared: `Ctx::<LightEnvironment>::new()`
/// is the read, and `Data::live(...)` over a `Signal<LightEnvironment>` is the way it is established.
pub const LIGHT: Ctx<LightEnvironment> = Ctx::new();

/// Lighting direction shared by elevation-based shadows.
///
/// Both angles are needed to know where a shadow falls: azimuth gives the
/// compass direction, altitude gives how far the shadow stretches (overhead
/// light casts almost no offset, horizon light casts a long one).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LightEnvironment {
    /// Horizontal angle in degrees: 0 = light from the right, 90 = from below.
    pub azimuth: f32,
    /// Vertical angle in degrees: 90 = directly overhead, 0 = horizon.
    pub altitude: f32,
    /// 0..1 multiplier on shadow opacity.
    pub intensity: f32,
}

impl LightEnvironment {
    pub const DEFAULT: Self = Self {
        azimuth: 135.0,
        altitude: 45.0,
        intensity: 1.0,
    };

    pub const fn from_angles(azimuth: f32, altitude: f32) -> Self {
        Self {
            azimuth,
            altitude,
            intensity: 1.0,
        }
    }

    /// Shadow offset for an element `elevation` px above the surface.
    pub fn offset_for(&self, elevation: f32) -> (f32, f32) {
        let horizontal = elevation * self.altitude.to_radians().cos();
        let az = self.azimuth.to_radians();
        (horizontal * az.cos(), horizontal * az.sin())
    }
}

impl Default for LightEnvironment {
    fn default() -> Self {
        Self::DEFAULT
    }
}
