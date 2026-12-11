// Responsibility: The timed branch of the transition grammar — an easing curve and a duration in
// either order, or a duration alone on the default curve.

use super::super::{text, Finite};
use super::super::{Error, Result};
use super::{Ease, Mode, Spec, DEFAULT_DURATION};

/// A timed transition. Every spelling that is not a spring ends up here, so the
/// errors this branch reports are the ones an author of `transition="…"` reads
/// most.
pub(super) fn timed(input: &str) -> Result<Spec> {
    const CURVE_HEAD: &str = "cubic-bezier(";
    if input
        .get(..CURVE_HEAD.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(CURVE_HEAD))
    {
        return custom_curve(input);
    }
    let tokens = text::tokens(input, &[]);
    match tokens.as_slice() {
        [(at, word)] => {
            if let Some(duration) = text::seconds(word) {
                return spec(duration, Ease::OutCubic, *at);
            }
            let ease = Ease::parse(word).ok_or_else(|| not_a_transition(*at, word))?;
            spec(DEFAULT_DURATION, ease, *at)
        }
        [(first_at, first), (second_at, second)] => {
            if let (Some(duration), Some(ease)) = (text::seconds(first), Ease::parse(second)) {
                return spec(duration, ease, *first_at);
            }
            if let (Some(ease), Some(duration)) = (Ease::parse(first), text::seconds(second)) {
                return spec(duration, ease, *second_at);
            }
            Err(Error::new(
                *second_at,
                format!("`{first}` and `{second}` are not a curve and a duration: {}", Ease::VOCABULARY),
            ))
        }
        _ => Err(Error::new(
            tokens[2].0,
            format!(
                "expected at most `<ease> <duration>`, found {} words",
                tokens.len()
            ),
        )),
    }
}

/// A `cubic-bezier(...)` head: inside the parentheses there are commas and
/// spaces, so the curve is one token whatever the whitespace says. Taken whole,
/// then whatever follows is the duration.
fn custom_curve(input: &str) -> Result<Spec> {
    let close = input.find(')').ok_or_else(|| {
        Error::new(
            0,
            "unclosed `cubic-bezier(` — expected `cubic-bezier(x1, y1, x2, y2)`",
        )
    })?;
    let spelled = &input[..=close];
    let ease = Ease::parse(spelled).ok_or_else(|| {
        Error::new(
            0,
            format!("`{spelled}` is not a cubic-bezier; expected four numbers"),
        )
    })?;
    let trailing = input[close + 1..].trim();
    if trailing.is_empty() {
        return spec(DEFAULT_DURATION, ease, close + 1);
    }
    let duration = text::seconds(trailing).ok_or_else(|| {
        Error::new(
            close + 1,
            format!("`{trailing}` is not a duration; expected `300ms`, `0.3s` or seconds"),
        )
    })?;
    spec(duration, ease, close + 1)
}

fn spec(duration: Finite, ease: Ease, at: usize) -> Result<Spec> {
    if duration > 0.0 {
        Ok(Spec {
            mode: Mode::Timed { duration, ease },
        })
    } else {
        Err(Error::new(
            at,
            format!("a duration must be greater than zero, found {duration}"),
        ))
    }
}

fn not_a_transition(at: usize, word: &str) -> Error {
    Error::new(
        at,
        format!(
            "`{word}` is not a transition; expected a curve ({}), a duration, or `spring…`",
            Ease::VOCABULARY
        ),
    )
}
