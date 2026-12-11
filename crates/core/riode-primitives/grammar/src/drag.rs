// Responsibility: The drag grammar — axis, snap points, bounds, elasticity, momentum and the
// release transition — parsed once into a `Spec` that core and the proc macro both render.

use riode_grammar::error::{Error, Result};
use riode_grammar::text;
use riode_grammar::transition;
use riode_grammar::Finite;

/// Which axis a drag reads.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Horizontal.
    X,
    /// Vertical.
    Y,
}

impl Axis {
    /// The axis words: `x`/`horizontal`, `y`/`vertical`.
    pub const VOCABULARY: &'static str = "`x` or `y` (`horizontal`/`vertical` also read)";

    /// An axis from its word, case-insensitive.
    pub fn parse(word: &str) -> Option<Self> {
        match text::normalize(word).as_str() {
            "x" | "horizontal" => Some(Self::X),
            "y" | "vertical" => Some(Self::Y),
            _ => None,
        }
    }
}

/// A parsed drag, with the defaults a bare `drag!("x")` gets.
///
/// `elastic` is the only field whose default is not the obvious one: `0.0`
/// means no give at all, which is what every drag written before the grammar
/// existed does, so a spec that does not mention elasticity cannot change a
/// single existing behaviour.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// The transition a release coasts through; `None` is the snappy spring.
    pub transition: Option<transition::Spec>,
    /// Which axis is read.
    pub axis: Axis,
    /// Points, in value coordinates, a release glides to.
    pub snap: Vec<f32>,
    /// The range the value is held inside, `(low, high)`, low first.
    pub bounds: Option<(f32, f32)>,
    /// Whether a release coasts with the gesture's velocity.
    pub momentum: bool,
    /// Overshoot allowed past a bound, as a fraction of the bounded range.
    pub elastic: f32,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            transition: None,
            axis: Axis::X,
            snap: Vec::new(),
            bounds: None,
            momentum: false,
            elastic: 0.0,
        }
    }
}

/// Parses the drag vocabulary (case-insensitive), a word per decision:
///
/// - `x` / `y` — the axis, also spellable `axis=x`. Defaults to `x`.
/// - `snap=0,110,220` — the points a release glides to, in value coordinates.
/// - `bounds=0,120` or `bounds=0..120` — the range the value is held inside.
///   Inverted bounds are ordered rather than refused: the runtime tolerates a
///   range assembled from live data, so the grammar must too.
/// - `elastic=0.15` — overshoot allowed past a bound, as a fraction of the
///   bounded range: the value follows the pointer one-for-one *at* the bound,
///   then asymptotically approaches `elastic × range` past it. `0` clamps hard,
///   which is the default; without bounds, elasticity has nothing to resist.
/// - `momentum` — a release coasts with the gesture's velocity.
/// - `transition=spring:smooth` — the transition the release coasts through.
///   One token, so a timed form has to be spelled without spaces (`transition=300ms`);
///   a transition that needs spaces is stated once, as a value, not inside a spec.
pub fn parse(input: &str) -> Result<Spec> {
    let mut spec = Spec::default();
    let mut seen: Vec<&'static str> = Vec::new();
    for (at, token) in text::tokens(input, &[]) {
        let Some((key, value)) = text::key_value(token) else {
            if let Some(axis) = Axis::parse(token) {
                once(&mut seen, "axis", at)?;
                spec.axis = axis;
            } else if text::normalize(token) == "momentum" {
                once(&mut seen, "momentum", at)?;
                spec.momentum = true;
            } else {
                return Err(Error::new(at, format!("`{token}` is not a drag: expected the axis ({}), `momentum`, or one of `snap=`, `bounds=`, `elastic=`, `transition=`", Axis::VOCABULARY)));
            }
            continue;
        };
        let value_at = at + key.len() + 1;
        match text::normalize(key).as_str() {
            "axis" => {
                once(&mut seen, "axis", at)?;
                spec.axis = Axis::parse(value).ok_or_else(|| {
                    Error::new(
                        value_at,
                        format!("expected {}, found `{value}`", Axis::VOCABULARY),
                    )
                })?;
            }
            "snap" => {
                once(&mut seen, "snap", at)?;
                spec.snap = numbers(value, value_at)?;
            }
            "bounds" => {
                once(&mut seen, "bounds", at)?;
                spec.bounds = Some(bounds(value, value_at)?);
            }
            "elastic" => {
                once(&mut seen, "elastic", at)?;
                spec.elastic = elastic(value, value_at)?;
            }
            "transition" => {
                once(&mut seen, "transition", at)?;
                spec.transition = Some(
                    transition::parse(value)
                        .map_err(|error| Error::new(value_at + error.at(), error.message()))?,
                );
            }
            other => {
                return Err(Error::new(
                    at,
                    format!("`{other}` is not a drag parameter; expected `axis`, `snap`, `bounds`, `elastic`, `transition` or the `momentum` flag"),
                ))
            }
        }
    }
    Ok(spec)
}

/// Refuses the same decision stated twice, which is always a typo rather than
/// an intention — the last writer would silently win.
fn once(seen: &mut Vec<&'static str>, name: &'static str, at: usize) -> Result<()> {
    if seen.contains(&name) {
        return Err(Error::new(at, format!("`{name}` is stated twice")));
    }
    seen.push(name);
    Ok(())
}

fn numbers(value: &str, at: usize) -> Result<Vec<f32>> {
    let mut numbers = Vec::new();
    let mut consumed = 0;
    for item in value.split(',') {
        let item_at = at + consumed + (item.len() - item.trim_start().len());
        numbers.push(
            text::number(item)
                .map(Finite::get)
                .ok_or_else(|| Error::new(item_at, format!("expected a number, found `{item}`")))?,
        );
        consumed += item.len() + 1;
    }
    Ok(numbers)
}

fn bounds(value: &str, at: usize) -> Result<(f32, f32)> {
    let pair = value
        .split_once("..")
        .or_else(|| value.split_once(','))
        .ok_or_else(|| {
            Error::new(
                at,
                format!("expected two numbers, `bounds=0,120` or `bounds=0..120`, found `{value}`"),
            )
        })?;
    let low = text::number(pair.0)
        .map(Finite::get)
        .ok_or_else(|| Error::new(at, format!("expected a number, found `{}`", pair.0)))?;
    let high_at = at + value.find(pair.1).unwrap_or(0);
    let high = text::number(pair.1)
        .map(Finite::get)
        .ok_or_else(|| Error::new(high_at, format!("expected a number, found `{}`", pair.1)))?;
    Ok(if low <= high { (low, high) } else { (high, low) })
}

fn elastic(value: &str, at: usize) -> Result<f32> {
    let elastic = text::number(value)
        .map(Finite::get)
        .ok_or_else(|| Error::new(at, format!("expected a number, found `{value}`")))?;
    if (0.0..=1.0).contains(&elastic) {
        Ok(elastic)
    } else {
        Err(Error::new(
            at,
            "`elastic=` is the overshoot allowed as a fraction of the bounded range, from 0 (none) to 1",
        ))
    }
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod drag_tests;
