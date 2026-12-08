// Responsibility: The axis vocabulary — the states an element or a component declares, the handle a condition reads, and the declared group a component publishes.

use std::cell::RefCell;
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

/// One named axis of one instance: its current value, and the source that publishes it.
///
/// There is no bit index and no capacity limit. A name is a name: the position it holds in the
/// element's `AXES` list is documentation, not address, so a group may publish `open` beside
/// `hovered` without either one owning an integer, and two declarations cannot disagree because
/// one of them was written first.
#[derive(Clone)]
struct AxisSlot {
    /// The name a condition tests, without the `@`. Static because it comes from a declaration.
    name: &'static str,
    /// The value when nothing publishes one — an override (`@hovered={true}`) or the router.
    value: bool,
    /// A published source, which wins over `value`: `expose!(open = is_open)` puts one here, and
    /// the read stays lazy, so a signal behind it is read when the condition asks, not when the
    /// body ran.
    source: Option<Rc<dyn Fn() -> bool>>,
}

#[derive(Default)]
struct AxesState {
    slots: Vec<AxisSlot>,
}

impl AxesState {
    fn index(&self, name: &str) -> Option<usize> {
        self.slots.iter().position(|slot| slot.name == name)
    }
}

/// A live handle to one instance's axes.
///
/// Created by the element's or the component's declaration, so a condition can read it before the
/// element is mounted; the input router, a call-site override and a body's `expose!` all write
/// through the same handle. Cloning is a refcount bump, which is what lets the builder keep one
/// copy and the condition closure keep another.
///
/// A read never subscribes: conditions are closures polled when the prop resolves, so the
/// obligation is invalidation, and the writer marks the node dirty.
///
/// [`ElementRef`]: crate::dsl::element_ref::ElementRef
#[derive(Clone, Default)]
pub struct Axes {
    state: Rc<RefCell<AxesState>>,
}

impl std::fmt::Debug for Axes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Axes").field("slots", &self.snapshot()).finish()
    }
}

impl Axes {
    /// A handle that declares nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// A handle declaring the names `specs` list, in that order, all clear.
    pub fn declaring(specs: &'static [AxisSpec]) -> Self {
        let slots = specs
            .iter()
            .map(|spec| AxisSlot {
                name: spec.name,
                value: false,
                source: None,
            })
            .collect();
        Self {
            state: Rc::new(RefCell::new(AxesState { slots })),
        }
    }

    /// Whether this handle publishes `name`.
    pub fn declares(&self, name: &str) -> bool {
        self.state.borrow().index(name).is_some()
    }

    /// Whether `name` holds right now.
    ///
    /// A published source wins over the stored value, and an undeclared name is `false` rather
    /// than an error: the compile-time [`declares`] assertion is what refuses a name a tag does not
    /// publish, so a read that reaches here already has the vocabulary.
    pub fn has(&self, name: &str) -> bool {
        let (source, value) = {
            let state = self.state.borrow();
            match state.index(name).map(|index| &state.slots[index]) {
                Some(slot) => (slot.source.clone(), slot.value),
                None => return false,
            }
        };
        source.map_or(value, |read| read())
    }

    /// Sets `name`. An undeclared name is ignored.
    pub fn set(&self, name: &str) {
        self.write(name, true);
    }

    /// Clears `name`. An undeclared name is ignored.
    pub fn clear(&self, name: &str) {
        self.write(name, false);
    }

    /// Writes `name` from one boolean, answering whether it changed.
    ///
    /// The router, a call-site override and a body's `expose!` all go through this, so what a
    /// condition reads and what a tool inspects are one store, never a copy of the writer's.
    pub fn write(&self, name: &str, on: bool) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(index) = state.index(name) else {
            return false;
        };
        let changed = state.slots[index].value != on;
        state.slots[index].value = on;
        changed
    }

    /// Publishes a source for `name`: the axis is whatever `source` reads.
    ///
    /// This is what a component body's `expose!` does, and it is the reason an axis can project
    /// state instead of owning it — `hovered` comes from the router, `open` from a signal, and a
    /// caller cannot tell them apart. A name the handle does not declare is ignored, so a body
    /// cannot publish into a group that does not name it.
    pub fn publish(&self, name: &str, source: impl Fn() -> bool + 'static) {
        let mut state = self.state.borrow_mut();
        let Some(index) = state.index(name) else {
            return;
        };
        state.slots[index].source = Some(Rc::new(source));
    }

    /// Every declared name with the value it holds, for a tool that renders a variant switcher.
    pub fn snapshot(&self) -> Vec<(&'static str, bool)> {
        let names: Vec<&'static str> = self
            .state
            .borrow()
            .slots
            .iter()
            .map(|slot| slot.name)
            .collect();
        names
            .into_iter()
            .map(|name| (name, self.has(name)))
            .collect()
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
    let mut index = 0;
    while index < axes.len() {
        if bytes_eq(axes[index].name, name) {
            return true;
        }
        index += 1;
    }
    false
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

/// The position of `name` in `axes`.
///
/// Position is *documentation* now, not address: a tool renders the declaration order, and a
/// condition resolves by name. Kept because "which names does this tag publish, in what order" is
/// a question both a reader and the devtools panel ask.
pub fn position(axes: &[AxisSpec], name: &str) -> Option<usize> {
    axes.iter().position(|spec| spec.name == name)
}

/// The axes of one node: the live handle, and nothing else.
///
/// It used to carry five bit indices — the resolved position of each router-written axis in the
/// element's `AXES` list — because the store *was* a mask. The store is a name table now, so the
/// type is the handle, and "does this node publish `hovered`" is a question the handle answers.
/// Built at definition time (an element that declares axes creates one in `into_def`), stored on
/// the node by reconciliation, written by the router on the transitions it already detects.
#[derive(Clone, Debug, Default)]
pub struct AxisBits {
    /// The live store; conditions read it, the router and an override write it.
    pub handle: Axes,
}

impl AxisBits {
    /// A node's axes for an element that declares `specs`.
    pub fn from_specs(specs: &'static [AxisSpec]) -> Self {
        Self {
            handle: Axes::declaring(specs),
        }
    }

    /// Whether the node publishes `name` at all.
    pub fn declares(&self, name: &str) -> bool {
        self.handle.declares(name)
    }

    /// Whether the node is latched disabled: the axis is declared and set.
    pub fn is_disabled(&self) -> bool {
        self.handle.has("disabled")
    }

    /// Whether the node is currently the chosen one of its sibling set.
    pub fn is_selected(&self) -> bool {
        self.handle.has("selected")
    }

    /// Latches (or clears) the selected axis through the shared handle.
    pub fn set_selected(&self, on: bool) {
        self.handle.write("selected", on);
    }

    /// Latches (or clears) the disabled axis through the shared handle.
    pub fn set_disabled(&self, on: bool) {
        self.handle.write("disabled", on);
    }
}
