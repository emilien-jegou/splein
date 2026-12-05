// Responsibility: Polymorphic element contract, erased UI node handle, and child list conversion.

use crate::dsl::core_props::{CoreProps, HasCoreProps};
use crate::foundation::Key;
use crate::reactive::ReactiveRuntime;
use crate::tree::{LayoutNode, NodeId, SubscriberRouter, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

pub trait ElementNode {
    fn key(&self) -> Option<Key>;
    fn core_props(&self) -> &CoreProps;
    /// The presence mode this element asks the engine to mount under, if any.
    /// Carried by wrappers (a `<if presence=…>` control tag's transport); the
    /// default is `None` — mount under the engine default (`Wait`).
    fn presence_mode(&self) -> Option<crate::dsl::presence::PresenceMode> {
        None
    }
    fn reconcile(
        &self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId;
}

/// Anything that renders into an `Element`.
pub trait IntoElement {
    fn into_element(self) -> Element;
}

impl IntoElement for Element {
    #[inline(always)]
    fn into_element(self) -> Element {
        self
    }
}

#[derive(Clone)]
pub struct Element(pub Rc<dyn ElementNode>);

impl Element {
    #[inline(always)]
    pub fn new<E: ElementNode + 'static>(node: E) -> Self {
        Self(Rc::new(node))
    }
    #[inline(always)]
    pub fn empty() -> Self {
        Self::new(EmptyElement)
    }
    #[inline(always)]
    pub fn key(&self) -> Option<Key> {
        self.0.key()
    }

    /// The presence mode this element asks the engine to mount under, if any.
    #[inline(always)]
    pub fn presence_mode(&self) -> Option<crate::dsl::presence::PresenceMode> {
        self.0.presence_mode()
    }

    #[inline(always)]
    pub fn reconcile(
        &self,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        if let Some(id) = existing.filter(|id| arena.is_valid(*id)) {
            // Component roots can be reconciled into a different element kind;
            // clear the previous boundary before the new element establishes
            // its own ownership (if any).
            arena.get_mut(id).component_owner = None;
        }
        self.0.reconcile(runtime, arena, router, existing)
    }

    pub fn with_key(self, key: impl Into<Key>) -> Self {
        Self::new(KeyedElement {
            key: key.into(),
            inner: self.0,
        })
    }

    pub fn summarize(&self) -> String {
        format!("Element key={:?}", self.key())
    }
}

/// Reading a finished element's props stays available; configuring them does not.
/// See [`HasCorePropsMut`]: without an implementation here, a fluent modifier on an
/// `Element` cannot compile.
impl HasCoreProps for Element {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps {
        self.0.core_props()
    }
}

pub trait IntoChildList {
    fn into_child_list(self) -> Vec<Element>;
}

impl IntoChildList for Element {
    #[inline(always)]
    fn into_child_list(self) -> Vec<Element> {
        vec![self]
    }
}

impl<T: IntoElement> IntoChildList for Vec<T> {
    fn into_child_list(self) -> Vec<Element> {
        self.into_iter().map(|item| item.into_element()).collect()
    }
}

impl<T: IntoElement, const N: usize> IntoChildList for [T; N] {
    fn into_child_list(self) -> Vec<Element> {
        self.into_iter().map(|item| item.into_element()).collect()
    }
}

macro_rules! impl_into_child_list_tuple {
    ($($T:ident),+) => {
        impl<$($T: IntoElement),+> IntoChildList for ($($T,)+) {
            #[allow(non_snake_case)]
            fn into_child_list(self) -> Vec<Element> {
                let ($($T,)+) = self;
                vec![$($T.into_element()),+]
            }
        }
    };
}

impl_into_child_list_tuple!(A, B);
impl_into_child_list_tuple!(A, B, C);
impl_into_child_list_tuple!(A, B, C, D);
impl_into_child_list_tuple!(A, B, C, D, E);
impl_into_child_list_tuple!(A, B, C, D, E, F);
impl_into_child_list_tuple!(A, B, C, D, E, F, G);
impl_into_child_list_tuple!(A, B, C, D, E, F, G, H);
impl_into_child_list_tuple!(A, B, C, D, E, F, G, H, I);
impl_into_child_list_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_into_child_list_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_into_child_list_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);

struct EmptyElement;
impl ElementNode for EmptyElement {
    fn key(&self) -> Option<Key> {
        None
    }
    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }
    fn reconcile(
        &self,
        rt: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        router: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        let Some(id) = existing.filter(|id| arena.is_valid(*id)) else {
            return arena.insert(LayoutNode::default());
        };
        crate::dsl::cleanup::clean_orphaned_children(rt, arena, router, id);
        let old_node = arena.get(id);
        let key = old_node.key.clone();
        let component_owner = old_node.component_owner.clone();
        let orphaned = router.unbind_node(id);
        {
            let mut runtime = rt.borrow_mut();
            for subscriber in orphaned {
                runtime.dispose_subscriber(subscriber);
            }
        }
        let node = arena.get_mut(id);
        *node = LayoutNode::default();
        node.key = key;
        node.component_owner = component_owner;
        id
    }
}

struct KeyedElement {
    key: Key,
    inner: Rc<dyn ElementNode>,
}
impl ElementNode for KeyedElement {
    fn key(&self) -> Option<Key> {
        Some(self.key.clone())
    }
    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }
    fn reconcile(
        &self,
        rt: &Rc<RefCell<ReactiveRuntime>>,
        arena: &mut TreeArena,
        r: &mut SubscriberRouter,
        existing: Option<NodeId>,
    ) -> NodeId {
        if let Some(id) = existing.filter(|id| arena.is_valid(*id)) {
            arena.get_mut(id).component_owner = None;
        }
        let id = self.inner.reconcile(rt, arena, r, existing);
        arena.bind_key(Some(self.key.clone()), id);
        id
    }
}
