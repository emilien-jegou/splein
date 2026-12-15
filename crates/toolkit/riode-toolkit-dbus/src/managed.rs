// Responsibility: Typed reads of one object's properties from a managed-objects tree.

use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Availability;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::{ManagedObjects, ObjectManager, OwnedValue};

/// One object of a managed tree: identity + the live property map. Cloning is
/// cheap; every read re-resolves the tree, so updates arrive for free.
#[derive(Clone)]
pub struct ManagedObject {
    pub path: String,
    pub interface: &'static str,
    objects: ObjectManager,
    runtime: Rc<RefCell<ReactiveRuntime>>,
}

fn one(map: &ManagedObjects, path: &str, interface: &str) -> Option<HashMap<String, OwnedValue>> {
    map.iter()
        .find(|(object, _)| object.as_str() == path)?
        .1
        .get(interface)
        .cloned()
}

#[bon::bon]
impl ManagedObject {
    /// A handle over one object path on this watch: property reads resolve live through the shared object map.
    #[builder]
    pub fn new(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        objects: ObjectManager,
        path: String,
        interface: &'static str,
    ) -> Self {
        Self {
            path,
            interface,
            objects,
            runtime,
        }
    }

    /// One property right now.
    pub fn get<T: TryFrom<OwnedValue> + 'static>(&self, name: &str) -> Option<T> {
        let map = self.objects.objects().get();
        one(&map, &self.path, self.interface)?
            .get(name)?
            .clone()
            .try_into()
            .ok()
    }

    /// One property as a `Computed` (re-reads the tree on change). `W` is
    /// the wire type, `T` the native one; misses read as `T::default()`.
    pub fn computed<W, T>(&self, name: &str, convert: impl Fn(W) -> T + 'static) -> Computed<T>
    where
        W: TryFrom<OwnedValue> + 'static,
        T: Clone + Default + 'static,
        W::Error: std::fmt::Debug,
    {
        let this = self.clone();
        let name = name.to_string();
        let convert = Rc::new(convert);
        Computed::new(Rc::clone(&self.runtime), move || {
            this.get::<W>(&name)
                .map(|value| (convert.clone())(value))
                .unwrap_or_default()
        })
    }

    /// The raw property map of this object right now (derived properties).
    pub fn map(&self) -> Option<HashMap<String, OwnedValue>> {
        let map = self.objects.objects().get();
        one(&map, &self.path, self.interface)
    }

    /// The tree (callers scanning objects need it).
    pub fn tree(&self) -> &ObjectManager {
        &self.objects
    }

    /// The runtime (callers deriving more `Computed`s need it).
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.runtime)
    }

    /// The tree's availability head.
    pub fn availability(&self) -> Availability {
        self.objects.availability()
    }
}
