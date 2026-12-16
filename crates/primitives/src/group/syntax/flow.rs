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

// `cols` and `rows` take a shape the enum grammars cannot express — `"3"`, `"200 | fill"`,
// `repeat(auto, clamp(180, fill, 320))` — so they share one literal grammar (`track`), parsed at
// macro time. One macro for the pair because they are one vocabulary: the axis is which prop holds
// the list, never a second set of forms.
macro_rules! track_props {
    ($($property:ident => $macro:ident),+ $(,)?) => {
        $(
            #[doc(hidden)]
            #[macro_export]
            macro_rules! $macro {
                ($value:literal) => {
                    $crate::__private::parse_prop! {
                        track { $property, ; $value }
                    }
                };
            }

            crate::__riode_define_prop_module!($property, $macro);
        )+
    };
}

track_props!(
    cols => __riode_group_cols_prop,
    rows => __riode_group_rows_prop,
);

// `auto-cols`/`auto-rows` are the *implicit* track: the one size every track past the stated list
// takes. Same grammar, read once — and `track_one` is what makes `auto-rows="160pt | 80pt"` a compile
// error rather than a list quietly read as its first entry.
macro_rules! track_one_props {
    ($($property:ident => $macro:ident),+ $(,)?) => {
        $(
            #[doc(hidden)]
            #[macro_export]
            macro_rules! $macro {
                ($value:literal) => {
                    $crate::__private::parse_prop! {
                        track_one { $property, ; $value }
                    }
                };
            }

            crate::__riode_define_prop_module!($property, $macro);
        )+
    };
}

track_one_props!(
    auto_cols => __riode_group_auto_cols_prop,
    auto_rows => __riode_group_auto_rows_prop,
);

// `wrap` is how a flow partitions when the axis runs out: `auto` starts a new line, `none` never
// does and the line overflows instead. The same word on `<row>` and `<col>`, because a vertical
// wrap is the same machinery — and `balanced` is not a value: it is the one non-greedy algorithm
// here, it needs its own measurement of every child before the first placement, and
// `roadmap/layout-dsl.md` holds it until then.
//
// Not to be confused with `<text wrap=…>`, which is how one *run* breaks its own lines. A container
// wraps its children; a run wraps its words.
enum_prop!(
    wrap,
    __riode_group_wrap_prop,
    "wrap",
    "Use `auto` to start a new line when the axis runs out, or `none` to let the line overflow.",
    {
        "auto" => ::riode::foundation::Wrap::Auto,
        "none" => ::riode::foundation::Wrap::None,
    }
);

// Where the next item goes, once the tracks are known. Three words: the default fills the cells in
// order, `dense` fills them in order while also reusing a cell a wider item skipped, and `masonry`
// drops each item into the shortest lane — the same tracks, no rows.
enum_prop!(
    pack,
    __riode_group_pack_prop,
    "pack",
    "Use `sequential` to fill the cells in order, `dense` to backfill a hole a wide item left, or \
     `masonry` to drop each item into the shortest lane.",
    {
        "sequential" => ::riode::foundation::Pack::Sequential,
        "dense" => ::riode::foundation::Pack::Dense,
        "masonry" => ::riode::foundation::Pack::Masonry,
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
            "Use start/left, center, end/right, stretch, baseline, or baseline(last).",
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
                // The two typographic words: the type inside the box, not the box. `(last)` picks
                // the trailing line for a run that wraps.
                "baseline" => ::riode::foundation::Alignment::Baseline,
                "baseline(last)" => ::riode::foundation::Alignment::BaselineLast,
            }
        );
    };
}


justify_prop!(justify, __riode_group_justify_prop, "justify");
// `content=` is the same distribution vocabulary, applied to the wrapped line bands.
justify_prop!(content, __riode_group_content_prop, "content");
items_prop!(items, __riode_group_items_prop, "items");
// The per-item override of `items=`: the same words, written on the child instead of the container,
// so `self-align="end"` moves one box in a band the container centered. Sizing still wins — a box
// that fills the band has nothing left to align against.
items_prop!(self_align, __riode_group_self_align_prop, "self_align");
// The other axis: same four words, written on the item, moving it through the share its container
// gave it rather than through the band it sits in.
items_prop!(self_justify, __riode_group_self_justify_prop, "self_justify");
// Both axes at once, as a default the two axis props override: `self-place="center"` is one word for
// `self-align=center self-justify=center`. One word and not two, unlike the container's `place=`: a
// single box has nothing to distribute *between*, so the main-axis half of the vocabulary is the four
// alignments and a corner is the two axis props.
items_prop!(self_place, __riode_group_self_place_prop, "self_place");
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

// When this box's `click` fires. `auto` is the default and reads the press chain: the press when
// nothing in it can take the press back, the release when something can. The two words are the
// escape hatches — `up` for a box that would rather be cancellable, `down` for a trigger that is
// fire-and-forget inside a surface that does own a gesture.
enum_prop!(
    activate,
    __riode_group_activate_prop,
    "activate",
    "Use `auto` (the default), `up`, or `down`.",
    {
        "auto" => ::riode::prelude::Activation::Auto,
        "up" => ::riode::prelude::Activation::Up,
        "down" => ::riode::prelude::Activation::Down,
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
