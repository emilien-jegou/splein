// Responsibility: Declares group flow, alignment, visibility, and hit-test props.

// `enum_prop` moved to `property_syntax` — see the macro's doc comment.
use super::imports::*;

// `axis=` is the `<scroll>` tag's word for the one fact: which way the viewport scrolls. It also
// states the content's main axis, so this enum is the flow *and* the viewport axis at once.
enum_prop!(
    axis,
    __riode_group_axis_prop,
    "axis",
    "Use `vertical`, `horizontal`, `both`, or `none` (clip without scrolling).",
    {
        "vertical" => ::riode_primitives::scroll::ScrollAxis::Vertical,
        "y" => ::riode_primitives::scroll::ScrollAxis::Vertical,
        "horizontal" => ::riode_primitives::scroll::ScrollAxis::Horizontal,
        "x" => ::riode_primitives::scroll::ScrollAxis::Horizontal,
        "both" => ::riode_primitives::scroll::ScrollAxis::Both,
        "xy" => ::riode_primitives::scroll::ScrollAxis::Both,
        "none" => ::riode_primitives::scroll::ScrollAxis::None,
        "hidden" => ::riode_primitives::scroll::ScrollAxis::None,
    }
);

// `cols` takes a shape the enum grammars cannot express — `"3"` or
// `repeat(auto-fit, 180)` — so it has its own literal grammar (`grid`), parsed at macro time.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_cols_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            grid { cols, ; $value }
        }
    };
}

crate::__riode_define_prop_module!(cols, __riode_group_cols_prop);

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

macro_rules! justify_prop {
    ($property:ident, $macro:ident, $name:literal) => {
        enum_prop!(
            $property,
            $macro,
            $name,
            "Use start/left, center, end/right, between, around, or evenly.",
            {
                "start" => ::riode::foundation::Distribution::Start,
                "left" => ::riode::foundation::Distribution::Start,
                "center" => ::riode::foundation::Distribution::Center,
                "end" => ::riode::foundation::Distribution::End,
                "between" => ::riode::foundation::Distribution::SpaceBetween,
                "space-between" => ::riode::foundation::Distribution::SpaceBetween,
                "around" => ::riode::foundation::Distribution::Around,
                "space-around" => ::riode::foundation::Distribution::Around,
                "evenly" => ::riode::foundation::Distribution::Evenly,
                "space-evenly" => ::riode::foundation::Distribution::Evenly,
            }
        );
    };
}

macro_rules! items_prop {
    ($property:ident, $macro:ident, $name:literal) => {
        enum_prop!(
            $property,
            $macro,
            $name,
            "Use start/left, center, end/right, or stretch.",
            {
                "start" => ::riode::foundation::Alignment::Start,
                "left" => ::riode::foundation::Alignment::Start,
                "top" => ::riode::foundation::Alignment::Start,
                "before" => ::riode::foundation::Alignment::Start,
                "center" => ::riode::foundation::Alignment::Center,
                "middle" => ::riode::foundation::Alignment::Center,
                "end" => ::riode::foundation::Alignment::End,
                "right" => ::riode::foundation::Alignment::End,
                "bottom" => ::riode::foundation::Alignment::End,
                "after" => ::riode::foundation::Alignment::End,
                "stretch" => ::riode::foundation::Alignment::Stretch,
            }
        );
    };
}


justify_prop!(justify, __riode_group_justify_prop, "justify");
// `content=` is the same distribution vocabulary, applied to the wrapped line bands.
justify_prop!(content, __riode_group_content_prop, "content");
items_prop!(items, __riode_group_items_prop, "items");
crate::__riode_define_literal_prop!(place, __riode_group_place_prop, place { "place", });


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
    "Use `present`, `absent`, or `hidden` (the same as `absent`).",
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

// The bar's style, in the platform's own four words. `automatic` is the device's answer — a wheel
// gets a permanent bar, a trackpad an overlay — so a page that says nothing still follows the
// desktop setting the person configured. The aliases are the words the previous enum used
// (`Visible`, `Auto`), kept here so a reader who learned them lands on the right arm.
enum_prop!(
    scrollbar,
    __riode_group_scrollbar_prop,
    "scrollbar",
    "Use `automatic`, `overlay`, `always`, or `hidden`.",
    {
        "automatic" => ::riode_primitives::scroll::ScrollerStyle::Automatic,
        "auto" => ::riode_primitives::scroll::ScrollerStyle::Automatic,
        "overlay" => ::riode_primitives::scroll::ScrollerStyle::Overlay,
        "scrolling" => ::riode_primitives::scroll::ScrollerStyle::Overlay,
        "always" => ::riode_primitives::scroll::ScrollerStyle::Always,
        "visible" => ::riode_primitives::scroll::ScrollerStyle::Always,
        "hidden" => ::riode_primitives::scroll::ScrollerStyle::Hidden,
        "never" => ::riode_primitives::scroll::ScrollerStyle::Hidden,
    }
);

// Where a snapping viewport settles: CSS `scroll-snap-align`'s four words, which is what the type
// already documents. The literal is checked while compiling — `ScrollSnap::parse` panics in debug on
// a typo, and a panic is not a diagnostic when the word is right there in the source.
enum_prop!(
    snap,
    __riode_group_snap_prop,
    "snap",
    "Use `none`, `start`, `end`, or `center`.",
    {
        "none" => ::riode_primitives::scroll::ScrollSnap::None,
        "start" => ::riode_primitives::scroll::ScrollSnap::Start,
        "end" => ::riode_primitives::scroll::ScrollSnap::End,
        "center" => ::riode_primitives::scroll::ScrollSnap::Center,
    }
);
