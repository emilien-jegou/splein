// Responsibility: Declarative UI tree specification, builders, reconciliation dispatch, and motion hooks.

pub use axis::{AxisKind, AxisMask, AxisSpec, Axes, HasAxes};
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
pub use portal::portal;
pub use portal_ref::{use_portal, PortalRef};
pub use presence::ExitDeclaration;
pub use presence_exit::ExitRun;
pub use reconciler::{reconcile, replace_child};
pub use ref_target::RefTarget;
pub use surface::SurfaceProps;

mod imports {
    pub(super) use crate::anim::{
        ease::Ease,
        timeline_seq::TimelineBuilder,
        transition::{Mode, Transition},
        variant::{VariantFactory, VariantMachine, bind_variants},
    };
    pub(super) use crate::reactive::prop::IntoPropValue;
    pub(super) use crate::foundation::{Chain, Geo, Key, LayerPaint, Pass, ResolvedRect};
    #[cfg(test)]
    pub(super) use crate::anim::Spring;
    #[cfg(test)]
    pub(super) use crate::dsl::ChildSegment;
    #[cfg(test)]
    pub(super) use crate::foundation::Position;
    #[cfg(test)]
    pub(super) use crate::foundation::{Sizing, Size, Transform};
    pub(super) use crate::input::event::{
        GlobalObserver, ObsEvent, PointerPhase, WHEEL_KIND, POINTER_KIND, WheelInfo,
    };
    pub(super) use crate::reactive::{
        Readable, ReactiveRuntime, Signal,
        context::{Ctx, Context},
        hooks::{current_scope, next_slot, no_scope, recall_value, remember_value},
    };
    #[cfg(test)]
    pub(super) use crate::anim::timeline_seq::timeline;
    #[cfg(test)]
    pub(super) use crate::reactive::{Cx, ambient_guard, tick, use_signal};
    #[cfg(test)]
    pub(super) use crate::runtime::{Engine, FrameReport};
    pub(super) use crate::tree::{
        DirtyFlags, LayoutNode, NodeId, SubscriberRouter, TreeArena,
    };
}

pub mod axis;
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

#[path = "flip_scale_tests.rs"]
mod flip_scale_tests;

#[path = "variant_tests.rs"]
mod variant_tests;

#[path = "reorder_tests.rs"]
mod reorder_tests;
pub mod group_def;
pub mod leaf;
pub mod leaf_def;
pub mod layout_id;
pub mod motion_config;
pub mod observer;
pub mod portal;
pub mod portal_ref;
pub mod presence;
pub mod presence_exit;
pub mod ref_target;
pub mod prop;
pub mod props_when;
pub mod reconcile_children;
pub mod reconciler;
pub mod reorder;
pub mod surface;
pub mod variant;
pub mod view_prop;
pub use props_when::{PropsWhen, WhenEntry};
pub use view_prop::{ApplyGroupProp, ExposedAttribute, GroupViewProp};
mod axis_tests;
mod observer_tests;

#[cfg(test)]
#[path = "leaf_ref_tests.rs"]
mod leaf_ref_tests;

#[cfg(test)]
#[path = "portal_ref_tests.rs"]
mod portal_ref_tests;
