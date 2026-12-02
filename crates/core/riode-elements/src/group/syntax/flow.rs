// Responsibility: Declares group flow, alignment, visibility, and hit-test props.

macro_rules! enum_prop {
    ($property:ident, $macro:ident, $name:literal, $help:literal, {
        $($variant:literal => $value:expr),+ $(,)?
    }) => {
        crate::__riode_define_literal_prop!($property, $macro, enum {
            $name,
            $help,
            $($variant => $value,)+
        });
    };
}

enum_prop!(
    scroll,
    __riode_group_scroll_prop,
    "scroll",
    "Use `vertical`, `horizontal`, or `both`.",
    {
        "vertical" => ::riode::prelude::ScrollAxis::Vertical,
        "y" => ::riode::prelude::ScrollAxis::Vertical,
        "horizontal" => ::riode::prelude::ScrollAxis::Horizontal,
        "x" => ::riode::prelude::ScrollAxis::Horizontal,
        "both" => ::riode::prelude::ScrollAxis::Both,
        "xy" => ::riode::prelude::ScrollAxis::Both,
    }
);

enum_prop!(
    flow_wrap,
    __riode_group_flow_wrap_prop,
    "flow_wrap",
    "Use `wrap` or `nowrap`.",
    {
        "wrap" => ::riode::foundation::FlowWrap::Wrap,
        "nowrap" => ::riode::foundation::FlowWrap::NoWrap,
        "no" => ::riode::foundation::FlowWrap::NoWrap,
        "none" => ::riode::foundation::FlowWrap::NoWrap,
    }
);

macro_rules! phys_align_prop {
    ($property:ident, $macro:ident, $name:literal) => {
        enum_prop!(
            $property,
            $macro,
            $name,
            "Use start/left, center, end/right, between, or stretch.",
            {
                "start" => ::riode::foundation::PhysAlign::Start,
                "left" => ::riode::foundation::PhysAlign::Start,
                "top" => ::riode::foundation::PhysAlign::Start,
                "before" => ::riode::foundation::PhysAlign::Start,
                "center" => ::riode::foundation::PhysAlign::Center,
                "middle" => ::riode::foundation::PhysAlign::Center,
                "end" => ::riode::foundation::PhysAlign::End,
                "right" => ::riode::foundation::PhysAlign::End,
                "bottom" => ::riode::foundation::PhysAlign::End,
                "after" => ::riode::foundation::PhysAlign::End,
                "between" => ::riode::foundation::PhysAlign::Between,
                "space-between" => ::riode::foundation::PhysAlign::Between,
                "stretch" => ::riode::foundation::PhysAlign::Stretch,
            }
        );
    };
}

phys_align_prop!(align, __riode_group_align_prop, "align");
phys_align_prop!(align_h, __riode_group_align_h_prop, "align_h");
phys_align_prop!(align_v, __riode_group_align_v_prop, "align_v");

enum_prop!(
    anchor,
    __riode_group_anchor_prop,
    "anchor",
    "Use a standard anchor such as `top-left` or `center`.",
    {
        "top-left" => ::riode::foundation::Anchor::TopLeft,
        "top" => ::riode::foundation::Anchor::Top,
        "top-right" => ::riode::foundation::Anchor::TopRight,
        "left" => ::riode::foundation::Anchor::Left,
        "center" => ::riode::foundation::Anchor::Center,
        "middle" => ::riode::foundation::Anchor::Center,
        "right" => ::riode::foundation::Anchor::Right,
        "bottom-left" => ::riode::foundation::Anchor::BottomLeft,
        "bottom" => ::riode::foundation::Anchor::Bottom,
        "bottom-right" => ::riode::foundation::Anchor::BottomRight,
    }
);

enum_prop!(
    hit_test,
    __riode_group_hit_test_prop,
    "hit_test",
    "Use `auto`, `opaque`, or `passthrough`.",
    {
        "auto" => ::riode::prelude::HitTest::Auto,
        "opaque" => ::riode::prelude::HitTest::Opaque,
        "passthrough" => ::riode::prelude::HitTest::Passthrough,
        "none" => ::riode::prelude::HitTest::Passthrough,
    }
);

enum_prop!(
    cursor,
    __riode_group_cursor_prop,
    "cursor",
    "Use `pointer`, `text`, `grab`, `grabbing`, `move`, `crosshair`, `not_allowed`, `wait`, `progress`, `help`, `zoom_in`, `zoom_out`, `all_scroll`, `resize_ew`, `resize_ns`, `resize_nwse`, `resize_nesw`, `copy`, or `default`.",
    {
        "default" => ::riode::prelude::CursorIcon::Default,
        "pointer" => ::riode::prelude::CursorIcon::Pointer,
        "text" => ::riode::prelude::CursorIcon::Ibeam,
        "ibeam" => ::riode::prelude::CursorIcon::Ibeam,
        "crosshair" => ::riode::prelude::CursorIcon::Crosshair,
        "move" => ::riode::prelude::CursorIcon::Move,
        "grab" => ::riode::prelude::CursorIcon::Grab,
        "grabbing" => ::riode::prelude::CursorIcon::Grabbing,
        "not_allowed" => ::riode::prelude::CursorIcon::NotAllowed,
        "wait" => ::riode::prelude::CursorIcon::Wait,
        "progress" => ::riode::prelude::CursorIcon::Progress,
        "help" => ::riode::prelude::CursorIcon::Help,
        "zoom_in" => ::riode::prelude::CursorIcon::ZoomIn,
        "zoom_out" => ::riode::prelude::CursorIcon::ZoomOut,
        "all_scroll" => ::riode::prelude::CursorIcon::AllScroll,
        "resize_ew" => ::riode::prelude::CursorIcon::ResizeEw,
        "resize_ns" => ::riode::prelude::CursorIcon::ResizeNs,
        "resize_nwse" => ::riode::prelude::CursorIcon::ResizeNwse,
        "resize_nesw" => ::riode::prelude::CursorIcon::ResizeNesw,
        "copy" => ::riode::prelude::CursorIcon::Copy,
    }
);

enum_prop!(
    display,
    __riode_group_display_prop,
    "display",
    "Use `flow` or `none`.",
    {
        "flow" => ::riode::foundation::Display::Flow,
        "none" => ::riode::foundation::Display::None,
    }
);

enum_prop!(
    position,
    __riode_group_position_prop,
    "position",
    "Use `flow`, `absolute`, or `fixed`.",
    {
        "flow" => ::riode::foundation::Position::Flow,
        "absolute" => ::riode::foundation::Position::Absolute,
        "fixed" => ::riode::foundation::Position::Fixed,
    }
);

enum_prop!(
    layout_presence,
    __riode_group_layout_presence_prop,
    "layout_presence",
    "Use `present`, `absent`, or `placeholder`.",
    {
        "present" => ::riode::foundation::LayoutPresence::Present,
        "absent" => ::riode::foundation::LayoutPresence::Absent,
        "hidden" => ::riode::foundation::LayoutPresence::Absent,
    }
);

macro_rules! bool_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!($property, $macro, bool { $name, });)+
    };
}

bool_props!(
    visible => __riode_group_visible_prop: "visible",
    clip => __riode_group_clip_prop: "clip",
    clip_x => __riode_group_clip_x_prop: "clip_x",
    clip_y => __riode_group_clip_y_prop: "clip_y",
    absolute => __riode_group_absolute_prop: "absolute",
    is_overlay => __riode_group_is_overlay_prop: "is_overlay",
    scrollable => __riode_group_scrollable_prop: "scrollable",
    isolate_children => __riode_group_isolate_children_prop: "isolate_children",
);
