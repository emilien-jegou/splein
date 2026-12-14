// Responsibility: Declares group sizing, position, ratio, and scalar props.

crate::__riode_define_literal_prop!(
    aspect_ratio,
    __riode_group_aspect_ratio_prop,
    ratio { "aspect_ratio", }
);

// The two placement props are written as coordinates rather than as strings — `span=(2, 1)`,
// `at=(0, _)` — so their macro takes one token tree instead of a literal. The grammar is
// `riode-grammar`'s pair reader; `_` is placement's word and never reaches Rust.
macro_rules! placement_props {
    ($($property:ident => $macro:ident),+ $(,)?) => {
        $(
            #[doc(hidden)]
            #[macro_export]
            macro_rules! $macro {
                ($value:tt) => {
                    $crate::__private::parse_prop! {
                        $property { $property, ; $value }
                    }
                };
            }

            crate::__riode_define_prop_module!($property, $macro);
        )+
    };
}

placement_props!(
    span => __riode_group_span_prop,
    at => __riode_group_at_prop,
);

// `gap` takes one value or CSS's rows/columns pair, which the px grammar cannot express.
crate::__riode_define_literal_prop!(gap, __riode_group_gap_prop, gap { gap, });

// `exit="opacity 0 y -20"` and `enter="…"` read one grammar between them. The
// literal is checked while compiling and then handed on unchanged: a phase's
// transition is the element's own `transition=`, which does not exist until the
// element is built, so there is nothing to lower here — only to refuse early.
crate::__riode_define_literal_prop!(exit, __riode_group_exit_prop, phases { "exit", });
crate::__riode_define_literal_prop!(enter, __riode_group_enter_prop, phases { "enter", });

// `from=` + `timeline=` — a motion whose playhead is the box's own travel through the viewport.
// `from=` reads the phase grammar above (with its timing words refused), `timeline=` the
// view-timeline grammar; both are checked at the literal and handed on unchanged, because a band
// resolves only against a box the engine has measured.
crate::__riode_define_literal_prop!(from, __riode_group_from_prop, phases { "from", });
crate::__riode_define_literal_prop!(timeline, __riode_group_timeline_prop, timeline { "timeline", });

// `transition="spring:snappy"` is checked while compiling, through the same
// grammar crate `transition!` uses. The prop stays `BUILTIN` as well, so a
// non-literal value (`transition=t`) still lowers through the setter.
crate::__riode_define_literal_prop!(
    transition,
    __riode_group_transition_prop,
    transition { "transition", }
);

// `drag="x snap=0,110,220 elastic=0.15 momentum"` — the words on the box. The
// literal lowers through `riode_primitives_grammar::drag`, the same parser `drag!(…)` calls,
// so the attribute and the macro cannot disagree. The prop stays `BUILTIN`, so a
// spec assembled from live data (`drag={spec}`) still reaches the setter.
crate::__riode_define_literal_prop!(drag, __riode_group_drag_prop, drag { "drag", });

// A gap axis is the same kind of answer `gap` is — a distance, in points or in device pixels — so it
// takes the one watched after it rather than the older `length_props!` that turned the value into a
// float at the door and lost the unit.
length_value_props!(
    gap_x => __riode_group_gap_x_prop: "gap_x",
    gap_y => __riode_group_gap_y_prop: "gap_y",
    // The pose offsets and the scroll offsets are distances too — `x="1px"` is a box that stays one
    // pixel off the edge whatever the display does.
    x => __riode_group_x_prop: "x",
    y => __riode_group_y_prop: "y",
    scroll_offset_x => __riode_group_scroll_offset_x_prop: "scroll_offset_x",
    scroll_offset_y => __riode_group_scroll_offset_y_prop: "scroll_offset_y",
    // A radius is a distance the same way: a one-pixel corner is a real design idiom, and the
    // shader resolves it against the surface it paints on.
    rounded => __riode_group_rounded_prop: "rounded",
    squircle => __riode_group_squircle_prop: "squircle",
);

length_props!(
    overscroll => __riode_group_overscroll_prop: "overscroll",
    // A bound on a size, through the same door as every other written length: `min-w="120pt"` and
    // `min-w=120` are one bound, and the string form names its unit because a string is the spelling
    // a reader meets out of context.
    min_w => __riode_group_min_w_prop: "min_w",
    max_w => __riode_group_max_w_prop: "max_w",
    min_h => __riode_group_min_h_prop: "min_h",
    max_h => __riode_group_max_h_prop: "max_h",
);

macro_rules! integer_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!(
            $property, $macro, integer { $name, "i32", -2147483648, 2147483647, }
        );)+
    };
}

integer_props!(
    z => __riode_group_z_prop: "z",
    z_index => __riode_group_z_index_prop: "z_index",
);

crate::__riode_define_literal_prop!(
    opacity,
    __riode_group_opacity_prop,
    number { "opacity", }
);

// `layout-motion="none"` — the box opts out of the glide the app turned on globally.
//
// The table has called this literal for as long as it has been a row, and there was no grammar
// behind it: `<g layout-motion="none">` lowered to a `group::syntax::layout_motion::__prop!` that
// did not exist, so the attribute did not compile while the *setter* (`impl Into<String>`, parsed
// at build time) would have taken the very same string. Words refused here rather than in
// `parse_layout_motion`, which panics in debug on a typo — a panic is not a diagnostic when the
// word is right there in the source.
crate::enum_prop!(
    layout_motion,
    __riode_group_layout_motion_prop,
    "layout_motion",
    "Use `animate` or `none`.",
    {
        "animate" => "animate",
        "glide" => "glide",
        "flip" => "flip",
        "none" => "none",
        "jump" => "jump",
        "instant" => "instant",
    }
);
