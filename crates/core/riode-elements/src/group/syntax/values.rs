// Responsibility: Declares group sizing, position, ratio, and scalar props.

define_literal_prop!(
    aspect_ratio,
    __riode_group_aspect_ratio_prop,
    ratio { "aspect_ratio", }
);

macro_rules! px_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(define_literal_prop!($property, $macro, px { $name, });)+
    };
}

px_props!(
    x => __riode_group_x_prop: "x",
    y => __riode_group_y_prop: "y",
    scroll_offset_x => __riode_group_scroll_offset_x_prop: "scroll_offset_x",
    scroll_offset_y => __riode_group_scroll_offset_y_prop: "scroll_offset_y",
    overscroll => __riode_group_overscroll_prop: "overscroll",
    gap => __riode_group_gap_prop: "gap",
    gap_x => __riode_group_gap_x_prop: "gap_x",
    gap_y => __riode_group_gap_y_prop: "gap_y",
    rounded => __riode_group_rounded_prop: "rounded",
    squircle => __riode_group_squircle_prop: "squircle",
);

macro_rules! integer_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(define_literal_prop!(
            $property, $macro, integer { $name, "i32", -2147483648, 2147483647, }
        );)+
    };
}

integer_props!(
    z => __riode_group_z_prop: "z",
    z_index => __riode_group_z_index_prop: "z_index",
);

define_literal_prop!(
    opacity,
    __riode_group_opacity_prop,
    number { "opacity", }
);
