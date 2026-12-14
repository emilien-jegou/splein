// Responsibility: Declares group margin and padding literal properties.

// `p` and `m` take a *box*: one to four values, lowered by the `box_spacing`
// grammar. The twelve axis and side props take **one** value each, and it goes
// through the same door: a side is points, device pixels or a share of the
// containing block, exactly as a box's token is — so `p="10%"` and `pl="10%"`
// cannot disagree about what a share is.
crate::__riode_define_literal_prop!(
    p,
    __riode_group_p_prop,
    box_spacing { "p", ::riode::foundation::Padding, }
);

crate::__riode_define_literal_prop!(
    m,
    __riode_group_m_prop,
    box_spacing { "m", ::riode::foundation::Margin, }
);

box_side_props!(
    px => __riode_group_px_prop: "px",
    py => __riode_group_py_prop: "py",
    pt => __riode_group_pt_prop: "pt",
    pb => __riode_group_pb_prop: "pb",
    pl => __riode_group_pl_prop: "pl",
    pr => __riode_group_pr_prop: "pr",
    mx => __riode_group_mx_prop: "mx",
    my => __riode_group_my_prop: "my",
    mt => __riode_group_mt_prop: "mt",
    mb => __riode_group_mb_prop: "mb",
    ml => __riode_group_ml_prop: "ml",
    mr => __riode_group_mr_prop: "mr",
);
