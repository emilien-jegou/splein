// Responsibility: The axis vocabulary — the engine-owned states an element may declare, the bit set that holds them, and the handle a condition reads.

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

    /// Sets the axis at `bit`. Called by the router and the focus controller.
    pub fn set(&self, bit: u8) {
        let mut mask = self.mask.get();
        mask.insert(bit);
        self.mask.set(mask);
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
        Some(index) if index < AXIS_CAPACITY => index as u8,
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
