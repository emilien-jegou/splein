// Responsibility: Declares group sizing, position, ratio, and scalar props.

crate::__riode_define_literal_prop!(
    aspect_ratio,
    __riode_group_aspect_ratio_prop,
    ratio { "aspect_ratio", }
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
// literal lowers through `riode_grammar::drag`, the same parser `drag!(…)` calls,
// so the attribute and the macro cannot disagree. The prop stays `BUILTIN`, so a
// spec assembled from live data (`drag={spec}`) still reaches the setter.
crate::__riode_define_literal_prop!(drag, __riode_group_drag_prop, drag { "drag", });

px_props!(
    x => __riode_group_x_prop: "x",
    y => __riode_group_y_prop: "y",
    scroll_offset_x => __riode_group_scroll_offset_x_prop: "scroll_offset_x",
    scroll_offset_y => __riode_group_scroll_offset_y_prop: "scroll_offset_y",
    overscroll => __riode_group_overscroll_prop: "overscroll",
    gap_x => __riode_group_gap_x_prop: "gap_x",
    gap_y => __riode_group_gap_y_prop: "gap_y",
    rounded => __riode_group_rounded_prop: "rounded",
    squircle => __riode_group_squircle_prop: "squircle",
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
