// Responsibility: The axis vocabulary — the states an element or a component declares, the handle a condition reads, and the declared group a component publishes.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use super::super::tree::NodeId;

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
///
/// Two declarations are the same axis when their *names* match — that is what
/// [`declares`] and [`position`] compare — so the spec derives no equality at
/// all: a [`default`](AxisSpec::default) is a constructor, and a comparison
/// that cannot see one would be a promise nobody can assert.
#[derive(Clone, Copy, Debug)]
pub struct AxisSpec {
    /// The name a condition tests, without the `@`.
    pub name: &'static str,
    /// What the runtime does with it once written.
    pub kind: AxisKind,
    /// What the axis reads before anything publishes it, when the declaration states one
    /// (`#[axe(default = false)]`). A `fn` rather than a value because the spec is `const`: the
    /// declaration's own default is a constructor, so the value is built per instance.
    pub default: Option<fn() -> AxisValue>,
}

/// The off value of a flag: what a momentary axis, a toggle and a selection read before anything
/// writes one.
fn off() -> AxisValue {
    Rc::new(false)
}

/// `@hovered` — the pointer is over the box, or over something inside it.
pub const HOVERED: AxisSpec = AxisSpec {
    name: "hovered",
    kind: AxisKind::Momentary,
    // Off, not unknown: "true while it holds" means it does not hold yet, and that is a value. Without
    // it a typed read of an unwritten `hovered` panics, which turns "the pointer is elsewhere" into an
    // incident.
    default: Some(off),
};

/// `@pressed` — a button went down on the box and has not come up.
pub const PRESSED: AxisSpec = AxisSpec {
    name: "pressed",
    kind: AxisKind::Momentary,
    // Off, not unknown: "true while it holds" means it does not hold yet, and that is a value. Without
    // it a typed read of an unwritten `hovered` panics, which turns "the pointer is elsewhere" into an
    // incident.
    default: Some(off),
};

/// `@focused` — the focus owner is this box.
pub const FOCUSED: AxisSpec = AxisSpec {
    name: "focused",
    kind: AxisKind::Momentary,
    // Off, not unknown: "true while it holds" means it does not hold yet, and that is a value. Without
    // it a typed read of an unwritten `hovered` panics, which turns "the pointer is elsewhere" into an
    // incident.
    default: Some(off),
};

/// `@disabled` — latched by its owner; suppresses the other bits.
pub const DISABLED: AxisSpec = AxisSpec {
    name: "disabled",
    kind: AxisKind::Toggle,
    // Off, not unknown: "true while it holds" means it does not hold yet, and that is a value. Without
    // it a typed read of an unwritten `hovered` panics, which turns "the pointer is elsewhere" into an
    // incident.
    default: Some(off),
};

/// `@selected` — chosen among its siblings.
pub const SELECTED: AxisSpec = AxisSpec {
    name: "selected",
    kind: AxisKind::Selection,
    // Off, not unknown: "true while it holds" means it does not hold yet, and that is a value. Without
    // it a typed read of an unwritten `hovered` panics, which turns "the pointer is elsewhere" into an
    // incident.
    default: Some(off),
};

/// One value, type-erased: what a write stores and what a published source returns.
///
/// `Any` rather than an enum of blessed types, because an axis is whatever the component says it
/// is — `bool`, `f32`, `usize`, an app enum, `Option<ItemId>`. An enum would put a closed list back
/// in a design that just deleted one.
pub type AxisValue = Rc<dyn Any>;

type Erased = AxisValue;

/// Where an axis's current value comes from, as a tool reports it.
///
/// The distinction is the one an author cannot see from the DSL: a name the call site wrote
/// (`@open={true}`), a name a body publishes (`expose!(open = is_open)`), a name the declaration
/// defaults, and a name nothing answers yet. An axis that "does nothing" is usually the last one, and
/// this is what says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisSource {
    /// A body published a source: the read stays live.
    Published,
    /// A value was written, once: a call-site override, or the engine's own latch.
    Written,
    /// The declaration states a default and nothing has overridden it.
    Default,
    /// Neither written, published, nor defaulted — the axis answers nothing.
    Unbound,
}

/// One declared axis, as a tool reads it: the name, what the runtime does with it, where the value
/// comes from, and the value itself when it is one this report can render.
///
/// A typed axis carries only [`AxisReport::flag`]'s absence: an `Rc<dyn Any>` has no `Display`, and
/// inventing one (a blessed type list) is the closed vocabulary this design deleted. `bound` still
/// answers the question that matters — *is anything publishing this name*.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisReport {
    /// The name a condition tests, without the `@`.
    pub name: &'static str,
    /// What the runtime does with it once written.
    pub kind: AxisKind,
    /// Where the current value comes from.
    pub source: AxisSource,
    /// The live value, for a boolean axis — the only one the report can render without a type.
    pub flag: Option<bool>,
}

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
    /// What the runtime does with it once written.
    kind: AxisKind,
    /// The last value written — an override, or the router for the engine's own names.
    value: Option<Erased>,
    /// A published source, which wins over `value`: `expose!(open = is_open)` puts one here, and
    /// the read stays lazy, so a signal behind it is read when the condition asks, not when the
    /// body ran.
    source: Option<Rc<dyn Fn() -> Erased>>,
    /// What the declaration states the value is before anything publishes or writes one. Last in
    /// precedence, because it is a statement about the axis, not an event on it.
    default: Option<Erased>,
}

impl AxisSlot {
    /// The value this axis holds now, source first. `None` when nothing has written or published.
    fn resolved(&self) -> Option<Erased> {
        match &self.source {
            Some(read) => Some(read()),
            None => self.value.clone().or_else(|| self.default.clone()),
        }
    }
}

#[derive(Default)]
struct AxesState {
    slots: Vec<AxisSlot>,
    /// The node this store was installed on, when reconciliation installed it. What a write has to
    /// dirty, once a reader has been found.
    owner: Cell<Option<NodeId>>,
    /// The stores whose values are derived from this one — a body that publishes another instance's
    /// read (`expose!(hovered = row.axis::<bool>("hovered"))`) registers itself here the first time
    /// it actually reads. Written by [`Axes::note_reader`], so the edge is discovered rather than
    /// declared: a published source is an opaque closure, and the read is the only moment both ends
    /// are in hand.
    ///
    /// Weak, because the edge is a fact about a *reader* that may unmount: a long-lived box read by a
    /// stream of short-lived ones would otherwise keep every one of their stores alive for the life of
    /// the page. Dead edges are swept where they are written, so the list is a set of live readers
    /// rather than a log of everyone who ever asked.
    readers: RefCell<Vec<Weak<RefCell<AxesState>>>>,
}

impl AxesState {
    fn index(&self, name: &str) -> Option<usize> {
        self.slots.iter().position(|slot| slot.name == name)
    }
}

thread_local! {
    /// The stores currently resolving, innermost last. An axis read that happens while this is
    /// non-empty is a read *by* the store on top, which is what lets a republished axis reach the
    /// node that consumes it without either side naming the other.
    static RESOLVING: RefCell<Vec<Rc<RefCell<AxesState>>>> = const { RefCell::new(Vec::new()) };
}

/// Puts a store on the resolve stack for as long as this frame lives.
struct ResolveFrame;

impl ResolveFrame {
    fn enter(store: &Rc<RefCell<AxesState>>) -> Self {
        RESOLVING.with(|stack| stack.borrow_mut().push(Rc::clone(store)));
        Self
    }
}

impl Drop for ResolveFrame {
    fn drop(&mut self) {
        RESOLVING.with(|stack| {
            stack.borrow_mut().pop();
        });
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
    /// The reconciler's slot, for a handle minted before the instance it names exists — a
    /// `ref`'s axes, or an element that binds its store late. `None` for a handle that owns its
    /// store outright, which is every handle a declaration mints.
    deferred: Option<DeferredStore>,
}

/// Two indirections because a deferred handle answers two questions separately: whether it has
/// been bound yet (the outer `Option`) and, once it has, which store it reads (the inner `Rc`).
/// Spelled once, because a nested type is a shape to reason about and this one appears in a
/// signature wherever a deferred handle is threaded through.
type DeferredStore = Rc<RefCell<Option<Rc<RefCell<AxesState>>>>>;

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

    /// A handle whose store arrives later: reads answer "nothing published" until [`Axes::bind_to`]
    /// points it at an instance.
    ///
    /// This is what a `ref` carries, because the address of an instance is written at the call site
    /// and that instance does not exist yet. The handle is usable immediately — a sibling's
    /// condition can read it in the same body — and resolves the moment the element binds.
    pub fn deferred() -> Self {
        Self {
            state: Rc::new(RefCell::new(AxesState::default())),
            deferred: Some(Rc::new(RefCell::new(None))),
        }
    }

    /// Points a deferred handle at `source`'s store. Called by reconciliation, not by client code.
    ///
    /// A handle that owns its store ignores this: swapping the store out from under the writers
    /// that already hold it would orphan every one of them.
    pub(crate) fn bind_to(&self, source: &Axes) {
        let Some(slot) = &self.deferred else {
            return;
        };
        *slot.borrow_mut() = Some(source.store());
    }

    /// The store this handle reads and writes.
    ///
    /// A deferred handle answers its own empty placeholder until it is bound, which is the honest
    /// answer: nothing publishes these names *yet*, and a condition reading them is false.
    fn store(&self) -> Rc<RefCell<AxesState>> {
        match &self.deferred {
            Some(slot) => slot
                .borrow()
                .clone()
                .unwrap_or_else(|| Rc::clone(&self.state)),
            None => Rc::clone(&self.state),
        }
    }

    /// Records the store on top of the resolve stack as a reader of this one, and enters this pair
    /// around a resolution so a source's own reads are attributed to it.
    fn note_reader(&self) {
        let store = self.store();
        RESOLVING.with(|stack| {
            let stack = stack.borrow();
            let Some(reader) = stack.last() else {
                return;
            };
            if Rc::ptr_eq(reader, &store) {
                return;
            }
            let owner = store.borrow();
            let mut readers = owner.readers.borrow_mut();
            readers.retain(|known| known.strong_count() > 0);
            if !readers
                .iter()
                .any(|known| known.upgrade().is_some_and(|known| Rc::ptr_eq(&known, reader)))
            {
                readers.push(Rc::downgrade(reader));
            }
        });
    }

    /// The nodes whose props read this store, transitively, this store's owner included.
    ///
    /// The fan-out a write owes: an axis is read by conditions on other nodes, so dirtying only the
    /// node that owns the store leaves every consumer frozen. The write path marks these nodes
    /// `INTERACTION` — the fact, not a domain — and each node's own subscribers choose what
    /// re-resolves.
    pub(crate) fn watched_nodes(&self) -> Vec<NodeId> {
        let mut out: Vec<NodeId> = Vec::new();
        let mut visited: Vec<Rc<RefCell<AxesState>>> = Vec::new();
        let mut pending = vec![self.store()];
        while let Some(store) = pending.pop() {
            if visited.iter().any(|seen| Rc::ptr_eq(seen, &store)) {
                continue;
            }
            let (owner, readers) = {
                let state = store.borrow();
                let owner = state.owner.get();
                let readers = state
                    .readers
                    .borrow()
                    .iter()
                    .filter_map(Weak::upgrade)
                    .collect::<Vec<_>>();
                (owner, readers)
            };
            if let Some(node) = owner {
                if !out.contains(&node) {
                    out.push(node);
                }
            }
            pending.extend(readers);
            visited.push(store);
        }
        out
    }

    /// Records the node this store is installed on. Called by reconciliation.
    pub(crate) fn install(&self, node: NodeId) {
        self.store().borrow().owner.set(Some(node));
    }

    /// A handle declaring the names `specs` list, in that order, all empty.
    pub fn declaring(specs: &'static [AxisSpec]) -> Self {
        let slots = specs
            .iter()
            .map(|spec| AxisSlot {
                name: spec.name,
                kind: spec.kind,
                value: None,
                source: None,
                default: spec.default.map(|make| make()),
            })
            .collect();
        Self {
            state: Rc::new(RefCell::new(AxesState {
                slots,
                ..AxesState::default()
            })),
            deferred: None,
        }
    }

    /// Whether this handle publishes `name`.
    pub fn declares(&self, name: &str) -> bool {
        self.store().borrow().index(name).is_some()
    }

    /// The value of `name`, read as `T`.
    ///
    /// `None` covers both "the handle does not declare it" and "nothing of that type has been
    /// written or published yet". A caller that wants the difference asks [`declares`]
    /// ([`Axes::declares`]) and then [`Axis::get`], which names the mistake.
    pub fn read<T: Clone + 'static>(&self, name: &str) -> Option<T> {
        // Before anything else: whoever is resolving above us is a reader of this store, and the
        // edge is what makes a write on it reach the node that consumes this name.
        self.note_reader();
        let store = self.store();
        let erased = {
            let state = store.borrow();
            let slot = &state.slots[state.index(name)?];
            let _frame = ResolveFrame::enter(&store);
            slot.resolved()?
        };
        erased.downcast_ref::<T>().cloned()
    }

    /// The boolean form of `name`: what `if @name` tests.
    ///
    /// A name holding something other than a boolean reads `false` rather than failing here — the
    /// condition has no type to check against, and the reader that wants the value uses
    /// [`Axes::axis`].
    pub fn has(&self, name: &str) -> bool {
        self.read::<bool>(name).unwrap_or(false)
    }

    /// What the declaration says the runtime should do with `name`, for a tool that renders it.
    pub fn kind(&self, name: &str) -> Option<AxisKind> {
        let store = self.store();
        let state = store.borrow();
        state.index(name).map(|index| state.slots[index].kind)
    }

    /// A read handle to `name`, typed as `T`.
    ///
    /// This is what a body uses to derive a condition from its own state:
    /// `move || axes.axis::<f32>("progress").get() > 0.8`.
    pub fn axis<T: Clone + 'static>(&self, name: &'static str) -> Axis<T> {
        Axis {
            handle: self.clone(),
            name,
            _marker: PhantomData,
        }
    }

    /// Sets a boolean `name` to on. An undeclared name is ignored.
    pub fn set(&self, name: &str) {
        self.write_flag(name, true);
    }

    /// Clears a boolean `name`. An undeclared name is ignored.
    pub fn clear(&self, name: &str) {
        self.write_flag(name, false);
    }

    /// Writes a boolean `name`, answering whether it changed.
    ///
    /// The router and the engine's own latches go through this, and the answer is what tells the
    /// writer whether the node needs dirtying at all.
    pub fn write_flag(&self, name: &str, on: bool) -> bool {
        let store = self.store();
        let mut state = store.borrow_mut();
        let Some(index) = state.index(name) else {
            return false;
        };
        let previous = state.slots[index]
            .value
            .as_ref()
            .and_then(|value| value.downcast_ref::<bool>().copied());
        state.slots[index].value = Some(Rc::new(on));
        previous != Some(on)
    }

    /// Writes `name` from any value.
    ///
    /// A call-site override (`@open={true}`) and a published source's own body both land here, so
    /// what a condition reads and what a tool inspects are one store, never a copy of the writer's.
    pub fn write<T: Clone + 'static>(&self, name: &str, value: T) {
        let store = self.store();
        let mut state = store.borrow_mut();
        let Some(index) = state.index(name) else {
            return;
        };
        state.slots[index].value = Some(Rc::new(value));
    }

    /// Publishes a source for `name`: the axis is whatever `source` reads.
    ///
    /// This is what a component body's `expose!` does, and it is the reason an axis can project
    /// state instead of owning it — `hovered` comes from the router, `open` from a signal, and a
    /// caller cannot tell them apart. A name the handle does not declare is ignored, so a body
    /// cannot publish into a group that does not name it.
    pub fn publish<T: Clone + 'static>(&self, name: &str, source: impl Fn() -> T + 'static) {
        let store = self.store();
        let mut state = store.borrow_mut();
        let Some(index) = state.index(name) else {
            return;
        };
        let erased: Rc<dyn Fn() -> Erased> = Rc::new(move || Rc::new(source()) as Erased);
        state.slots[index].source = Some(erased);
    }

    /// Every declared axis with where its value comes from and what it reads.
    ///
    /// What a devtools panel lists, and what makes "this axis does nothing" answerable: an
    /// `Unbound` name is a condition nobody feeds, a `Published` one is live, and a `Written` one is
    /// a statement the call site made once.
    pub fn report(&self) -> Vec<AxisReport> {
        let store = self.store();
        let state = store.borrow();
        state
            .slots
            .iter()
            .map(|slot| {
                let source = if slot.source.is_some() {
                    AxisSource::Published
                } else if slot.value.is_some() {
                    AxisSource::Written
                } else if slot.default.is_some() {
                    AxisSource::Default
                } else {
                    AxisSource::Unbound
                };
                let flag = slot
                    .resolved()
                    .and_then(|value| value.downcast_ref::<bool>().copied());
                AxisReport {
                    name: slot.name,
                    kind: slot.kind,
                    source,
                    flag,
                }
            })
            .collect()
    }

    /// Every declared name with the boolean it holds, for a tool that renders a variant switcher.
    pub fn snapshot(&self) -> Vec<(&'static str, bool)> {
        // Collected on purpose: `has` reads name by name through its own borrow, so the names have
        // to be out of the store's `RefCell` before the first read asks for it again.
        #[expect(
            clippy::needless_collect,
            reason = "the collect ends the borrow that `has` would otherwise re-take"
        )]
        let names: Vec<&'static str> = self
            .store()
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

/// A value read from an axis: the marker a view's `@name` in a value position expands to.
///
/// `w={@progress * 300.0}` cannot be a snapshot — the expression would freeze at build time and
/// look identical at the call site — so the whole expression becomes this closure, and the prop
/// re-reads it wherever it resolves. The name is deliberately ugly: it appears in generated code
/// and in one macro's marker check, never in an app.
#[doc(hidden)]
pub fn __riode_axis_live<T: Clone + 'static>(
    read: impl Fn() -> T + 'static,
) -> crate::reactive::prop::Prop<T> {
    crate::reactive::prop::Prop::dynamic(read)
}

/// A read handle to one named axis of one instance.
///
/// It cannot be written: the writer is the component that owns the state, or the engine. A caller
/// reads it, and in Rust that means a condition closure it passes to a prop — the DSL spells the
/// same read `if @name` and `@name` in value position.
#[derive(Clone)]
pub struct Axis<T> {
    handle: Axes,
    name: &'static str,
    _marker: PhantomData<fn() -> T>,
}

impl Axis<bool> {
    /// Whether the flag is on — what a bare `if @name` asks.
    ///
    /// A flag that nothing has written reads `false`, which is what a momentary axis means ("true
    /// while it holds"): before the first pointer event, `hovered` is not unknown, it is off. A
    /// typed axis has no such answer, which is why this method exists only for `Axis<bool>` — a
    /// bare `if @progress` on an `f32` is a "no method `is_set`" error at the call site rather than
    /// a plausible `false`.
    pub fn is_set(&self) -> bool {
        self.handle.has(self.name)
    }
}

impl<T: Clone + 'static> Axis<T> {
    /// Points this instance's axis at whatever `source` says.
    ///
    /// A value is written once (`@open={true}`); a signal or a computed is *published*, so the axis
    /// stays live (`@open={is_open}`). One door, and it is checked against the declaration: the
    /// accessor's `T` is the field's type, so `@hovered={2}` on a `bool` axis is a type error at the
    /// call site rather than a write nothing reads.
    pub fn set(&self, source: impl crate::reactive::prop::IntoProp<T>) {
        use super::super::reactive::prop::Prop;
        match source.into_prop() {
            Prop::Static(value) => self.handle.write(self.name, value),
            Prop::Dynamic(read) => self.handle.publish(self.name, move || read()),
            // A context read resolves against the node that evaluates it, which is where a
            // published source is read too.
            Prop::Context(context) => self.handle.publish(self.name, move || {
                Prop::Context(context.clone()).evaluate()
            }),
        }
    }

    /// The value this axis holds now.
    ///
    /// Panics, naming the axis and its type, when the declaration publishes nothing of that type —
    /// a `false` here would be a plausible lie, and `#[axes]` made the type a promise.
    pub fn get(&self) -> T {
        self.handle
            .read::<T>(self.name)
            .unwrap_or_else(|| panic!("{}", self.unbound_message()))
    }

    /// The value, or `fallback` when nothing publishes one yet.
    pub fn get_or(&self, fallback: T) -> T {
        self.handle.read::<T>(self.name).unwrap_or(fallback)
    }

    /// Whether the component declares this axis at all.
    pub fn declared(&self) -> bool {
        self.handle.declares(self.name)
    }

    /// Whether something publishes or has written a value of this axis's type.
    pub fn is_bound(&self) -> bool {
        self.handle.read::<T>(self.name).is_some()
    }

    /// The name, without the `@`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    fn unbound_message(&self) -> String {
        format!(
            "axis `@{}` has no value of type `{}`: the component declares it, but nothing publishes \
             it — add `expose!({} = …)` to its body, or a `#[axe(default = …)]` initial value",
            self.name,
            std::any::type_name::<T>(),
            self.name.replace('-', "_"),
        )
    }
}

impl<T: Clone + 'static> crate::reactive::SignalRead<T> for Axis<T> {
    /// Reads the axis, so an axis can be the source a body republishes or a prop follows — the
    /// same door a signal goes through, which is why `expose!(hovered = row.axis::<bool>("hovered"))`
    /// needs no axis-specific spelling of its own.
    fn get(&self) -> T {
        Axis::get(self)
    }
}

impl<T> std::fmt::Debug for Axis<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Axis")
            .field("name", &self.name)
            .field("bound", &self.handle.declares(self.name))
            .finish()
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

/// A tag's axes interface: the type that answers `@name` by name.
///
/// [`HasAxes`] answers *which* names, as a const list — everything a compile-time assertion needs.
/// This answers *which type* resolves them, which is what a typed read requires: `@progress` lowers
/// to `<Tag as AxesAccess>::Group::with(handle).progress()`, so the compiler sees the declaration's
/// own return type (`Axis<f32>`) instead of a string lookup. The macro never learns the type; it
/// only names the accessor, and inference does the rest.
///
/// Separate from [`HasAxes`] rather than folded into it because an associated *type* has no stable
/// default: a tag that declares no axes would have to name a type it does not have, so it stays a
/// one-line `impl HasAxes for Tag {}` and simply does not implement this.
pub trait AxesAccess {
    /// The declared interface type — the `#[axes]` struct the tag's names come from.
    type Group: AxesGroup;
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
        self.handle.write_flag("selected", on);
    }

    /// Latches (or clears) the disabled axis through the shared handle.
    pub fn set_disabled(&self, on: bool) {
        self.handle.write_flag("disabled", on);
    }
}
