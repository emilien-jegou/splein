// Responsibility: Declarative UI tree specification, builders, reconciliation dispatch, and motion hooks.

pub use axis::{Axis, AxisKind, AxisSpec, Axes, AxesAccess, HasAxes};
pub use children::{flatten_segments, ChildSegment};
pub use children_list::{index_keyed_list, keyed_list};
pub use contextual::ContextualElement;
pub use component::{
    component_scope, component_scope_named, component_scope_named_in, panic_message, scoped,
    Component, Provider, ProviderProps,
};
pub use core_props::{CoreElement, CoreProps, HasCoreProps};
pub use diff::ChildOp;
pub use element::{Element, ElementNode, IntoElement};
pub use element_ref::ElementRef;
pub use boundary::Boundary;
pub use place::{Coord, Extent};
pub use flip::{use_layout, use_ref, FlipHandle};
pub use container_def::ContainerDef;
pub use primitive::{PrimitiveBuilder, PrimitiveProps};
pub use primitive_def::PrimitiveDef;
pub use motion_config::{use_motion_config, MotionConfig, MOTION_CONFIG};
pub use observer::{use_observer, ObserverBuilder, ObserverHandle};
pub use children_content::Children;
pub use portal::portal;
pub use portal_ref::{use_portal, PortalRef};
pub use presence::ExitDeclaration;
pub use presence_exit::{Base as PresenceBase, ExitRun};
pub use reconcile_ctx::ReconcileCtx;
pub use ref_target::RefTarget;
pub use scroll_timeline::ScrollTimeline;
pub use splice::{view_child, IntoSplice, Run};
pub use surface::{SurfaceGate, SurfaceProps};

mod contextual;
mod imports {
    pub(super) use crate::anim::{
        ease::Ease,
        timeline_seq::TimelineBuilder,
        transition::{Mode, Transition},
        variant::{VariantFactory, VariantMachine, bind_variants},
    };
    pub(super) use crate::dsl::core_props::CoreProps;
    pub(super) use crate::dsl::element::{Element, ElementNode, IntoElement};
    pub(super) use crate::dsl::reconcile_ctx::ReconcileCtx;
    pub(super) use crate::reactive::Computed;
    pub(super) use crate::reactive::SubscriberId;
    pub(super) use crate::reactive::prop::{IntoProp, Prop};
    pub(super) use crate::foundation::{
        Anchor, Chain, Geo, Key, LayerPaint, Pass, Position, ResolvedRect, Size,
    };
    #[cfg(test)]
    pub(super) use crate::anim::Spring;
    #[cfg(test)]
    pub(super) use crate::dsl::ChildSegment;
    pub(super) use crate::foundation::Sizing;
    #[cfg(test)]
    pub(super) use crate::foundation::{Direction, Gap, LayoutConfig, Transform};
    pub(super) use crate::input::HitTest;
    pub(super) use crate::input::event::{
        GlobalObserver, ObsEvent, PointerEvent, PointerPhase, WHEEL_KIND, POINTER_KIND, WheelInfo,
    };
    pub(super) use crate::reactive::{
        Readable, ReactiveRuntime, Signal,
        context::{Ctx, Data},
        hooks::{current_scope, next_slot, no_scope, recall_value, remember_value},
    };
    #[cfg(test)]
    pub(super) use crate::anim::Segment;
    #[cfg(test)]
    pub(super) use crate::anim::timeline_seq::timeline;
    #[cfg(test)]
    pub(super) use crate::a11y::Accessibility;
    #[cfg(test)]
    pub(super) use crate::input::ClickInfo;
    pub(super) use crate::input::handler::Handler;
    pub(super) use crate::input::handlers::{HandlerSet, Propagation};
    #[cfg(test)]
    pub(super) use crate::reactive::{Cx, ambient_guard, tick, use_memo, use_signal};
    #[cfg(test)]
    pub(super) use crate::runtime::incident::{default_registry, incidents, serial};
    #[cfg(test)]
    pub(super) use crate::runtime::{Engine, FrameReport};
    pub(super) use crate::runtime::incident::{note, IncidentKind};
    pub(super) use crate::tree::{
        DirtyFlags, LayoutNode, NodeId, SubscriberRouter, TreeArena,
    };
    pub(super) use std::cell::RefCell;
}

pub mod axis;
pub mod children;
pub mod children_content;
pub mod children_list;
pub mod cleanup;
pub mod component;
pub mod component_manifest;
pub mod vocabulary_artifact;
pub mod core_props;
pub mod diff;
pub mod element;
pub mod element_ref;
pub mod flip;
#[cfg(test)]
#[path = "flip_layout_tests.rs"]
mod flip_layout_tests;
#[cfg(test)]
#[path = "layout_motion_policy_tests.rs"]
mod layout_motion_policy_tests;

#[path = "flip_scale_tests.rs"]
mod flip_scale_tests;

#[path = "variant_tests.rs"]
mod variant_tests;

#[path = "reorder_tests.rs"]
mod reorder_tests;
pub mod container_def;
pub mod primitive;
pub mod primitive_def;
pub mod layout_id;
pub mod motion_config;
pub mod observer;
pub mod boundary;
pub mod place;
pub mod placement;
pub mod popup;
pub(crate) mod popup_overlay;
pub mod portal;
pub mod portal_ref;
pub(crate) mod portal_registry;
pub mod presence;
pub mod presence_exit;
pub mod ref_target;
pub mod live_props;
pub mod prop;
pub mod painted_arms;
pub mod scroll_timeline;
#[cfg(test)]
#[path = "duplicate_key_tests.rs"]
mod duplicate_key_tests;
pub mod reconcile_children;
pub mod reconcile_ctx;
pub mod reconcile_depth;
pub mod reconciler;
pub mod reorder;
pub mod splice;
#[cfg(test)]
#[path = "splice_tests.rs"]
mod splice_tests;
pub mod surface;
pub mod variant;

pub use variant::VariantsExt;
pub mod view_prop;
pub use painted_arms::{apply_arms, PaintArm};
#[cfg(feature = "devtools")]
pub use view_prop::AppliedProp;
pub use view_prop::{ApplyGroupProp, PaintSlot};
mod axis_tests;
#[cfg(test)]
mod component_boundary_tests;
mod observer_tests;

#[cfg(test)]
#[path = "leaf_ref_tests.rs"]
mod leaf_ref_tests;

#[cfg(test)]
#[path = "portal_ref_tests.rs"]
mod portal_ref_tests;
#[cfg(test)]
#[path = "portal_teardown_tests.rs"]
mod portal_teardown_tests;
#[cfg(test)]
#[path = "portal_events_tests.rs"]
mod portal_events_tests;
#[cfg(test)]
#[path = "portal_registry_tests.rs"]
mod portal_registry_tests;
#[cfg(test)]
#[path = "unmount_disposal_tests.rs"]
mod unmount_disposal_tests;
#[cfg(test)]
#[path = "departure_and_motion_tests.rs"]
mod departure_and_motion_tests;
#[cfg(test)]
#[path = "enter_hook_tests.rs"]
mod enter_hook_tests;
#[cfg(test)]
#[path = "keyed_list_identity_tests.rs"]
mod keyed_list_identity_tests;
#[cfg(test)]
#[path = "scoped_tests.rs"]
mod scoped_tests;
#[cfg(test)]
#[path = "container_delta_tests.rs"]
mod container_delta_tests;
