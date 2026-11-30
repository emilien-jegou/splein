// Responsibility: Declarative UI tree specification, builders, reconciliation dispatch, and motion hooks.

pub use children::{flatten_segments, ChildSegment};
pub use children_list::{index_keyed_list, keyed_list};
pub use component::{
    component_scope, component_scope_named, panic_message, view_child, Component, IntoSplice,
    Provider,
};
pub use core_props::{CoreElement, CoreProps, HasCoreProps};
pub use diff::ChildOp;
pub use element::{Element, ElementNode, IntoElement};
pub use element_ref::ElementRef;
pub use flip::{use_flip, use_layout, use_ref, FlipHandle};
pub use group_def::GroupDef;
pub use leaf::{LeafBuilder, LeafProps};
pub use leaf_def::LeafDef;
pub use motion_config::{use_motion_config, MotionConfig, MOTION_CONFIG};
pub use observer::{use_observer, ObserverBuilder, ObserverHandle};
pub use presence::{ExitDeclaration, ExitRun};
pub use reconciler::{reconcile, replace_child};
pub use surface::SurfaceProps;

pub mod children;
pub mod children_list;
pub mod cleanup;
pub mod component;
pub mod core_props;
pub mod diff;
pub mod element;
pub mod element_ref;
pub mod flip;
#[cfg(test)]
#[path = "flip_layout_tests.rs"]
mod flip_layout_tests;
pub mod group_def;
pub mod leaf;
pub mod leaf_def;
pub mod layout_id;
pub mod motion_config;
pub mod observer;
pub mod presence;
pub mod prop;
pub mod reconcile_children;
pub mod reconciler;
pub mod surface;
pub mod view_prop;
pub use view_prop::{ApplyGroupProp, ExposedAttribute, GroupViewProp};
mod observer_tests;
