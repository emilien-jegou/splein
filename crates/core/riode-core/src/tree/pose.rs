// Responsibility: Animated translation, rotation, and scale pose composition.

use crate::foundation::Transform;
use std::rc::Rc;

#[derive(Default, Clone)]
pub struct PoseBindings {
    pub x: Option<Rc<dyn Fn() -> f32>>,
    pub y: Option<Rc<dyn Fn() -> f32>>,
    pub scale: Option<Rc<dyn Fn() -> f32>>,
    pub rotation: Option<Rc<dyn Fn() -> f32>>,
}

impl PoseBindings {
    #[inline(always)]
    pub fn is_bound(&self) -> bool {
        self.x.is_some() || self.y.is_some() || self.scale.is_some() || self.rotation.is_some()
    }

    pub fn compose(&self) -> Transform {
        let mut out = Transform::IDENTITY;
        if let Some(x) = &self.x {
            let v = x();
            if v != 0.0 {
                out.tx = v;
            }
        }
        if let Some(y) = &self.y {
            let v = y();
            if v != 0.0 {
                out.ty = v;
            }
        }
        if let Some(deg) = &self.rotation {
            let v = deg();
            if v != 0.0 {
                out = out.multiply(&Transform::from_rotation_degrees(v));
            }
        }
        if let Some(s) = &self.scale {
            let v = s();
            if v != 1.0 {
                out = out.multiply(&Transform::from_scale(v, v));
            }
        }
        out
    }
}
