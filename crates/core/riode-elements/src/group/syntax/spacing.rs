// Responsibility: Declares group margin and padding literal properties.

macro_rules! spacing_props {
    ($($property:ident => $macro:ident : $name:literal, $ty:path),+ $(,)?) => {
        $(define_literal_prop!(
            $property, $macro, box_spacing { $name, $ty, }
        );)+
    };
}

spacing_props!(
    margin => __riode_group_margin_prop: "margin", ::riode::foundation::Margin,
    padding => __riode_group_padding_prop: "padding", ::riode::foundation::Padding,
);

macro_rules! px_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(define_literal_prop!($property, $macro, px { $name, });)+
    };
}

px_props!(
    p => __riode_group_p_prop: "p",
    px => __riode_group_px_prop: "px",
    py => __riode_group_py_prop: "py",
    pt => __riode_group_pt_prop: "pt",
    pb => __riode_group_pb_prop: "pb",
    pl => __riode_group_pl_prop: "pl",
    pr => __riode_group_pr_prop: "pr",
    m => __riode_group_m_prop: "m",
    mx => __riode_group_mx_prop: "mx",
    my => __riode_group_my_prop: "my",
    mt => __riode_group_mt_prop: "mt",
    mb => __riode_group_mb_prop: "mb",
    ml => __riode_group_ml_prop: "ml",
    mr => __riode_group_mr_prop: "mr",
);
