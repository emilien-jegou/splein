// Responsibility: The `spring` branch of the transition grammar — a preset, physics by name, physics
// in order, or the `bounce`/`duration` design pair, and the rule that says which.

use super::super::{text, Finite};
use super::super::{Error, Result};
use super::{Physics, Preset, Spring, DEFAULT_SPRING_MASS, DEFAULT_SPRING_PERIOD};

/// A spring from the parameters after a leading `spring`. `base` is where those
/// parameters start in the author's string, so an offset computed inside the
/// token walk names a byte of the whole literal.
pub(super) fn spring(parameters: &str, base: usize) -> Result<Spring> {
    let tokens = text::tokens(parameters, &[':']);
    if tokens.is_empty() {
        return Ok(Spring::Preset(Preset::Snappy));
    }
    let mut preset = None;
    let mut ordered = Vec::new();
    let mut stiffness = None;
    let mut damping = None;
    let mut mass = None;
    let mut bounce = None;
    let mut duration = None;
    for (at, token) in tokens {
        let at = base + at;
        let Some((key, value)) = text::key_value(token) else {
            if let Some(found) = Preset::parse(token) {
                if preset.replace(found).is_some() {
                    return Err(Error::new(at, "two presets name one spring; pick one"));
                }
            } else if let Some(found) = text::number(token) {
                ordered.push(found);
            } else {
                return Err(Error::new(at, format!("`{token}` is not a spring parameter: expected {}, or `stiffness=`, `damping=`, `mass=`, `bounce=`, `duration=`", Preset::VOCABULARY)));
            }
            continue;
        };
        let key = text::normalize(key);
        let slot = match key.as_str() {
            "stiffness" => &mut stiffness,
            "damping" => &mut damping,
            "mass" => &mut mass,
            "bounce" => &mut bounce,
            "duration" => &mut duration,
            _ => return Err(Error::new(at, format!("`{key}` is not a spring parameter; expected `stiffness`, `damping`, `mass`, `bounce` or `duration`"))),
        };
        if slot.is_some() {
            return Err(Error::new(at, format!("`{key}=` is stated twice")));
        }
        let read = if key == "duration" {
            text::seconds(value)
        } else {
            text::number(value)
        };
        *slot = Some(read.ok_or_else(|| Error::new(at, format!("`{key}=` needs a number")))?);
    }
    let named = stiffness.is_some() || damping.is_some() || mass.is_some();
    let designed = bounce.is_some() || duration.is_some();
    let in_order = !ordered.is_empty();
    match (preset, named, designed, in_order) {
        (Some(preset), false, false, false) => Ok(Spring::Preset(preset)),
        (None, true, false, false) => Ok(Spring::Physics(named_physics(
            stiffness, damping, mass, base,
        )?)),
        (None, false, false, true) => Ok(Spring::Physics(ordered_physics(&ordered, base)?)),
        (None, false, true, false) => Ok(Spring::Physics(designed_physics(
            duration, bounce, base,
        )?)),
        (Some(_), _, _, _) => Err(Error::new(base, "a preset is a named spring; write the physics (`bounce=`/`duration=` or `stiffness=`/`damping=`) instead of retuning it")),
        (None, _, true, _) => Err(Error::new(base, "`bounce`/`duration` and `stiffness`/`damping`/`mass` are two statements of one spring; pick one")),
        (None, true, false, true) => Err(Error::new(base, "write the physics in order (`spring:400 34`) or by name (`stiffness=400 damping=34`), not both")),
        // The token walk only accepts a preset, a number or a known key, so one
        // of the four kinds above is always set; this arm is unreachable in
        // practice and says so by falling back to the default shape.
        (None, false, false, false) => Ok(Spring::Preset(Preset::Snappy)),
    }
}

fn named_physics(
    stiffness: Option<Finite>,
    damping: Option<Finite>,
    mass: Option<Finite>,
    at: usize,
) -> Result<Physics> {
    let (Some(stiffness), Some(damping)) = (stiffness, damping) else {
        return Err(Error::new(at, "a spring by name needs `stiffness=` and `damping=` (optionally `mass=`), or `bounce=`/`duration=` instead"));
    };
    let mass = mass.unwrap_or(DEFAULT_SPRING_MASS);
    check(stiffness.get(), damping.get(), mass.get(), at)
}

fn ordered_physics(numbers: &[Finite], at: usize) -> Result<Physics> {
    let (stiffness, damping, mass) = match numbers {
        [stiffness, damping] => (*stiffness, *damping, DEFAULT_SPRING_MASS),
        [stiffness, damping, weight] => (*stiffness, *damping, *weight),
        other => {
            return Err(Error::new(
                at,
                format!(
                    "expected `stiffness damping [mass]` — two or three numbers, found {}",
                    other.len()
                ),
            ))
        }
    };
    check(stiffness.get(), damping.get(), mass.get(), at)
}

/// The design pair. `bounce` is the overshoot allowed, `duration` the natural
/// period; critical damping is `bounce = 0`, and `damping = 2ζ√stiffness` with
/// `ζ = 1 - bounce` for mass `1`.
fn designed_physics(
    duration: Option<Finite>,
    bounce: Option<Finite>,
    at: usize,
) -> Result<Physics> {
    let period = duration.unwrap_or(DEFAULT_SPRING_PERIOD);
    let bounce = bounce.unwrap_or(Finite::constant(0.0));
    if period <= 0.0 {
        return Err(Error::new(
            at,
            "`duration=` must be greater than zero — it is the spring's natural period",
        ));
    }
    if !(0.0..=1.0).contains(&bounce.get()) {
        return Err(Error::new(
            at,
            "`bounce=` is the overshoot allowed, from 0 (none) to 1 (undamped)",
        ));
    }
    // The arithmetic lives in [`feel_physics`], which `Spring::from_feel` also reads: one
    // conversion for the two spellings. A period near zero overflows to `inf` there rather than
    // in the integrator, and the `None` arm is what refuses it.
    super::feel_physics(bounce.get(), period.get()).ok_or_else(|| {
        Error::new(
            at,
            "a spring's parameters must be finite numbers — `inf` and `NaN` never settle",
        )
    })
}

/// A spring needs a real restoring force, no negative damping and real mass.
/// Everything downstream (a negative stiffness, a zero mass) returns NaN from
/// the integrator, which is a permanently repainting frame rather than a bad
/// number.
fn check(stiffness: f32, damping: f32, mass: f32, at: usize) -> Result<Physics> {
    let Some(physics) = Physics::new(stiffness, damping, mass) else {
        return Err(Error::new(
            at,
            "a spring's parameters must be finite numbers — `inf` and `NaN` never settle",
        ));
    };
    if physics.stiffness > 0.0 && physics.damping >= 0.0 && physics.mass > 0.0 {
        Ok(physics)
    } else {
        Err(Error::new(
            at,
            "a spring needs `stiffness > 0`, `damping >= 0` and `mass > 0`",
        ))
    }
}

