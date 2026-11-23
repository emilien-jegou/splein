// Responsibility: Exposes text property literal macros under property paths.

macro_rules! property_module {
    ($name:ident, $macro:ident) => {
        pub mod $name {
            pub use $macro as __prop;
        }
    };
}

property_module!(color, __riode_text_color_prop);
property_module!(text_color, __riode_text_color_named_prop);
property_module!(align, __riode_text_align_prop);
property_module!(wrap, __riode_text_wrap_prop);
property_module!(overflow, __riode_text_overflow_prop);
property_module!(decoration, __riode_text_decoration_prop);
property_module!(line_height, __riode_text_line_height_prop);
property_module!(lh, __riode_text_lh_prop);
property_module!(size, __riode_text_size_prop);
property_module!(s, __riode_text_s_prop);
property_module!(margin, __riode_text_margin_prop);
property_module!(selectable, __riode_text_selectable_prop);
property_module!(weight, __riode_text_weight_prop);
property_module!(max_lines, __riode_text_max_lines_prop);
property_module!(selection_fill, __riode_text_selection_fill_prop);
property_module!(font_family, __riode_text_font_family_prop);
