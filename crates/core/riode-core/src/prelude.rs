// Single responsibility: Convenient top-level re-exports for declarative application authoring.

pub use crate::anim::{
    ControllerHandle, Ease, Millis, PlayState, Repeat, Segment, Spring, Transition, Tween,
};
pub use crate::app::{
    App, AppConfig, AppExtension, FpsLimit, OpenWindows, OverlayCaps, OverlayPainter, WindowHandle,
    WindowId, WindowOptions, Windows,
};
pub use crate::dsl::{
    ApplyGroupProp, Boundary, Component, Element, FlipHandle, PaintSlot, IntoElement,
    PrimitiveBuilder, PrimitiveProps, PortalRef, Provider, ProviderProps, scoped, use_layout, use_portal,
    use_ref, portal,
};
pub use crate::dsl::presence::{
    use_enter, use_exit, use_exit_block, use_leaving, Arrival, Enter, Exit, ExitCompletion,
};
// The channel a `<Provider grant={…}>` carries is declared with
pub use crate::dsl::{use_motion_config, use_observer, MotionConfig, MOTION_CONFIG};
pub use crate::event::EventStream;
// Only the authoring vocabulary, not the whole of `foundation`: the module also
// holds engine contracts, and a prelude is the one import an app always has
// (`roadmap/audit.md` H4).
pub use crate::foundation::authoring::*;
// Hot reload is dev-loop machinery — file watching and `dlopen` — and the
// prelude is the app author's namespace; the names are reached through
// `hot_reload::` when a dev tool needs them.
pub use crate::input::{
    Activation, Callback, CancelInfo, ClickInfo, ClipboardPayload, ContextInfo, CursorIcon, DragInfo,
    DragPayload, FileDrop, FocusInfo,
    GesturePhase, Handler, HitTest, HoverInfo, InputInfo, KeyCode,
    KeyEvent, LongPressInfo, Mods,
    PinchInfo, PointerButton, PointerEvent, PointerKind, PointerPhase, Propagation, SwipeDirection,
    SwipeInfo, WheelInfo,
};
pub use crate::reactive::{
    ambient_guard, batch, pump_tasks, spawn_task, use_async, use_callback, use_camera,
    use_clipboard, use_drag_out, use_effect,
    use_effect_post_layout, use_file_drop, use_frame_clock, use_frame_steps, use_interval,
    use_interval_toggle,
    use_hook, use_memo, use_resource, use_service, use_signal, use_signal_keyed, use_timeout, use_window,
    use_window_focused,
    use_window_size,
    AmbientGuard,
    AsyncValue,
    Computed, Ctx, Data, DragOut,
    Cx, Effect, IntoLength, IntoProp, Memo, PostLayoutId, Prop, PropDefault, Resource,
    ResourceHandle,
    Signal, SignalRead,
    TaskHandle,
};
pub use crate::runtime::{Engine, FrameDiagnostics, FrameReport};
pub use crate::tree::{PrimitiveAdapter, PrimitiveShape, Primitive};
pub use crate::use_signal;
pub use riode_macros::{axes, component, expose};
pub use riode_macros::use_format;
