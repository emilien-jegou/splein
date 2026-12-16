// Single responsibility: States the moment of a press that an element's click fires at.

/// When a box's `click` happens: at the press that starts it, at the release that ends it, or
/// wherever the press chain says.
///
/// A click settled at the release means "pressed *and* released on this box, undisturbed", and the
/// wait is the price of being able to take it back. Most boxes never take it back: a trigger whose
/// whole answer is to mount something holds no gesture, sits in no selectable run and cannot be
/// dragged off, so the second half of the gesture decides nothing and costs the caller's own hold —
/// 50-120 ms of a person's finger on the button — before the handler is even asked.
///
/// So the default is derived rather than chosen. [`Auto`](Self::Auto) reads the press chain: if
/// nothing in it can take the press back, the click fires at the press; if anything can, it waits.
/// The two explicit values are the escape hatches for the boxes where the derivation is right in
/// general and wrong for this one element.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Activation {
    /// Derived from the press chain: the press when nothing can take it back, the release when
    /// something can.
    ///
    /// "Can take it back" is exactly the set of things that turn a press into something other than a
    /// click — a drag or swipe handler, a selectable run, clickable content (whose span is hit-tested
    /// at the click's position, so it must be the release's position), `on:long-press`, or
    /// `on:pointer-up`, which reads the release and must come before a click that follows it. A
    /// claimed press never activates at all, at either moment.
    ///
    /// What it deliberately does **not** see: a second finger landing after the press, which the
    /// tracker answers by disarming the click. A touch box that would rather be cancellable writes
    /// `activate="up"`.
    #[default]
    Auto,
    /// The release: a click needs the press and the release on the same box, unmoved.
    Up,
    /// The press: the box is asked the moment the pointer goes down on it, and never again at the
    /// release that ends the same press.
    ///
    /// Still the engine's press — the `pressed` axis, focus, the selection ladder and every
    /// `on:pointer-down` handler run exactly as for any other box, and a claimed press or a
    /// secondary button still delivers no click. What moves is the moment, and the payload is the
    /// release's: the click count is the one this press will land as, so a double-click's second
    /// press is asked as a `2` either way.
    Down,
}

impl Activation {
    /// Whether a press on a box that declares this fires its click now.
    ///
    /// `cancellable` is the press chain's answer to "can anything take this press back" — the one
    /// fact the derivation needs, so the rule is a pure function of the declaration and the chain
    /// and can be read without a tree.
    #[inline]
    pub fn activates_on_down(self, cancellable: bool) -> bool {
        match self {
            Self::Auto => !cancellable,
            Self::Up => false,
            Self::Down => true,
        }
    }
}
