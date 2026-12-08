// Responsibility: The axis vocabulary — the engine-owned states an element may declare, the bit set that holds them, the handle a condition reads, and the declared group a component publishes.

use std::cell::Cell;
use std::rc::Rc;

/// How the runtime resolves an axis once something writes it.
///
/// The distinction exists for the resolver and for tools, not for the view: a
/// momentary axis is a fact about the pointer or the focus ring, a toggle is
/// latched by its owner until cleared, and a selection is one of a set the
/// owner chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisKind {
    /// True while the condition holds — `hovered`, `pressed`, `focused`.
    Momentary,
    /// Latched by its owner until cleared — `disabled`.
    Toggle,
    /// One of a set its owner chooses — `selected`.
    Selection,
}

/// One state an element declares, by the name a view tests.
///
/// The name is what `if @name` matches. It is declared in the element's own
/// [`HasAxes`] and read by a `const` assertion at the call site, so the DSL
/// holds no list of names to keep in sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisSpec {
    /// The name a condition tests, without the `@`.
    pub name: &'static str,
    /// What the runtime does with it once written.
    pub kind: AxisKind,
}

/// `@hovered` — the pointer is over the box, or over something inside it.
pub const HOVERED: AxisSpec = AxisSpec {
    name: "hovered",
    kind: AxisKind::Momentary,
};

/// `@pressed` — a button went down on the box and has not come up.
pub const PRESSED: AxisSpec = AxisSpec {
    name: "pressed",
    kind: AxisKind::Momentary,
};

/// `@focused` — the focus owner is this box.
pub const FOCUSED: AxisSpec = AxisSpec {
    name: "focused",
    kind: AxisKind::Momentary,
};

/// `@disabled` — latched by its owner; suppresses the other bits.
pub const DISABLED: AxisSpec = AxisSpec {
    name: "disabled",
    kind: AxisKind::Toggle,
};

/// `@selected` — chosen among its siblings.
pub const SELECTED: AxisSpec = AxisSpec {
    name: "selected",
    kind: AxisKind::Selection,
};

/// How many axes one element may declare: the mask is a `u8`.
pub const AXIS_CAPACITY: usize = 8;

/// The set of axes an element is in right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AxisMask(u8);

impl AxisMask {
    /// The empty set.
    pub const EMPTY: Self = Self(0);

    /// Whether the axis at `bit` is set.
    pub const fn has(self, bit: u8) -> bool {
        self.0 & (1u8 << bit) != 0
    }

    /// Sets the axis at `bit`.
    pub const fn insert(&mut self, bit: u8) {
        self.0 |= 1u8 << bit;
    }

    /// Clears the axis at `bit`.
    pub const fn remove(&mut self, bit: u8) {
        self.0 &= !(1u8 << bit);
    }

    /// The raw bits, for a tool that enumerates states.
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// A live handle to one element's axes.
///
/// Created by the element's definition, so a condition can read it before the
/// element is mounted; the input router writes the bits through the same
/// handle once the node exists — the same joint ownership [`ElementRef`] uses
/// for geometry. Cloning is a refcount bump, which is what lets the builder
/// keep one copy and the condition closure keep another.
///
/// A read never subscribes: conditions are closures polled when the prop
/// resolves, so the obligation is invalidation, and the writer marks the node
/// dirty.
///
/// [`ElementRef`]: crate::dsl::element_ref::ElementRef
#[derive(Clone, Default)]
pub struct Axes {
    mask: Rc<Cell<AxisMask>>,
}

impl std::fmt::Debug for Axes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Axes").field("mask", &self.mask.get().bits()).finish()
    }
}

impl Axes {
    /// A handle whose axes are all clear.
    pub fn new() -> Self {
        Self {
            mask: Rc::new(Cell::new(AxisMask::EMPTY)),
        }
    }

    /// Whether the axis at `bit` is set.
    pub fn has(&self, bit: u8) -> bool {
        self.mask.get().has(bit)
    }

    /// Every state at once, for a tool that renders a variant switcher.
    pub fn get(&self) -> AxisMask {
        self.mask.get()
    }

    /// Sets the axis at `bit`. Called by the router, the focus controller and a call-site override.
    pub fn set(&self, bit: u8) {
        let mut mask = self.mask.get();
        mask.insert(bit);
        self.mask.set(mask);
    }

    /// Writes the axis at `bit` from one boolean.
    ///
    /// An override (`@hovered={true}`) and the router both go through this handle, so what a
    /// condition reads and what a tool inspects are one mask, never a copy of the call site's.
    pub fn write(&self, bit: u8, on: bool) {
        if on {
            self.set(bit);
        } else {
            self.clear(bit);
        }
    }

    /// Clears the axis at `bit`.
    pub fn clear(&self, bit: u8) {
        let mut mask = self.mask.get();
        mask.remove(bit);
        self.mask.set(mask);
    }
}

/// The axes an element declares.
///
/// Defaulted, so a tag with no axes says nothing at all and needs no
/// boilerplate. A tag that offers states implements this next to its
/// `build()`, and exports `pub const AXES: &[AxisSpec] =
/// <Element as HasAxes>::AXES;` so `view!` can name it without knowing the
/// element type.
pub trait HasAxes {
    /// The axis names `if @name` may test on this element.
    const AXES: &'static [AxisSpec] = &[];
}

/// A declared set of axes a component publishes as one value.
///
/// The group is the interface, not a bag of bools: its type names what the component exposes, the
/// body splats it onto the box that owns the state (`@=axes`), and the call site can override a
/// name in it. One handle travels with the value, so the box, the body and a tool read one mask.
///
/// Written with `#[axes]`:
///
/// ```ignore
/// #[axes]
/// pub struct ButtonAxes { hovered: bool, pressed: bool }
///
/// #[component]
/// fn Button(#[axe(group)] axes: ButtonAxes, label: Prop<String>) -> impl IntoElement {
///     view! { <row @=axes if @hovered { fill="#2a2a31" } /> }
/// }
/// ```
pub trait AxesGroup: HasAxes + Clone + Default + 'static {
    /// The instance's handle — the one the router writes and a condition reads.
    fn handle(&self) -> Axes;

    /// The same group, pointed at the handle a call site minted.
    fn with(handle: Axes) -> Self;
}

/// Whether `axes` declares `name`.
///
/// A `const` fn so the macro can make it a compile-time assertion: an
/// undeclared name fails the build, naming the element.
pub const fn declares(axes: &[AxisSpec], name: &str) -> bool {
    find(axes, name).is_some()
}

/// The bit index of `name` in `axes`.
///
/// The macro emits this as a `const`, next to a [`declares`] assertion that
/// carries the readable message — a formatting `panic!` is not const-callable,
/// so the message is built in the macro and passed as a literal.
pub const fn bit(axes: &[AxisSpec], name: &str) -> u8 {
    match find(axes, name) {
        Some(index) if index < AXIS_CAPACITY => {
            // The guard is the proof: `AXIS_CAPACITY` is eight, and a `const fn` has no
            // `try_from` to say so.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "guarded by `index < AXIS_CAPACITY` in this arm"
            )]
            let bit = index as u8;
            bit
        }
        _ => panic!("riode: axis bit requested for an undeclared or over-capacity axis"),
    }
}

/// The position of `name` in `axes`.
const fn find(axes: &[AxisSpec], name: &str) -> Option<usize> {
    let mut index = 0;
    while index < axes.len() {
        if bytes_eq(axes[index].name, name) {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// Compares two strings in a const context.
const fn bytes_eq(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// The router-written axes of one node: the live handle plus the bit index
/// each router-written axis resolved to in the element's own `AXES` list.
///
/// Built at definition time (an element that declares axes creates one in
/// `into_def`), stored on the node by reconciliation, written by the router
/// on the transitions it already detects. A bit of `UNDECLARED` means the
/// element's `AXES` does not carry that axis — the router skips the write.
#[derive(Clone, Debug, Default)]
pub struct AxisBits {
    /// The live mask; conditions read it, the router writes it.
    pub handle: Axes,
    /// The bit of `@hovered`, or [`Self::UNDECLARED`].
    pub hovered: u8,
    /// The bit of `@pressed`, or [`Self::UNDECLARED`].
    pub pressed: u8,
    /// The bit of `@focused`, or [`Self::UNDECLARED`].
    pub focused: u8,
    /// The bit of `@disabled`, or [`Self::UNDECLARED`].
    pub disabled: u8,
    /// The bit of `@selected`, or [`Self::UNDECLARED`].
    pub selected: u8,
}

impl AxisBits {
    /// A bit index for an axis the element's list does not carry.
    pub const UNDECLARED: u8 = u8::MAX;

    /// Resolves the router-written bits against an element's declaration.
    pub fn from_specs(specs: &'static [AxisSpec]) -> Self {
        let resolve = |name: &str| match find(specs, name) {
            Some(index) if index < AXIS_CAPACITY => {
                // The guard is the proof, as in `bit`: eight axes, one `u8`.
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "guarded by `index < AXIS_CAPACITY` in this arm"
                )]
                let bit = index as u8;
                bit
            }
            _ => Self::UNDECLARED,
        };
        Self {
            handle: Axes::new(),
            hovered: resolve("hovered"),
            pressed: resolve("pressed"),
            focused: resolve("focused"),
            disabled: resolve("disabled"),
            selected: resolve("selected"),
        }
    }

    /// Whether the node is latched disabled: the bit is declared and set.
    pub fn is_disabled(&self) -> bool {
        self.disabled != Self::UNDECLARED && self.handle.has(self.disabled)
    }

    /// Whether the node is currently the chosen one of its sibling set.
    pub fn is_selected(&self) -> bool {
        self.selected != Self::UNDECLARED && self.handle.has(self.selected)
    }

    /// Latches (or clears) the selected bit through the shared handle.
    pub fn set_selected(&self, on: bool) {
        if self.selected != Self::UNDECLARED {
            if on {
                self.handle.set(self.selected);
            } else {
                self.handle.clear(self.selected);
            }
        }
    }

    /// Latches (or clears) the disabled bit through the shared handle.
    pub fn set_disabled(&self, on: bool) {
        if self.disabled != Self::UNDECLARED {
            if on {
                self.handle.set(self.disabled);
            } else {
                self.handle.clear(self.disabled);
            }
        }
    }
}
