// Responsibility: Pins that a source's blank lines survive shaping — the line count is the source's,
// not a cleanup's.

/// The lines one paragraph shapes to: the count, and how tall the paragraph claims to be.
fn shape(content: &str) -> (usize, f32) {
    let ctx = crate::text::TextContext::new();
    ctx.load_font(crate::text::DEFAULT_FONT);
    let cfg = crate::text::TextConfig {
        content: content.to_string(),
        size: 16.0,
        ..crate::text::TextConfig::default()
    };
    let layout = ctx.shape_config(
        &cfg,
        riode_core::foundation::Constraints::loose(400.0, f32::INFINITY),
        false,
    );
    (layout.lines.len(), layout.total_size.height.into())
}

/// A blank line the source wrote is a blank line on screen (T05).
///
/// The cleanup this replaced collapsed any run of empty lines to one, "around explicit breaks", on
/// the theory that the shaper emitted a phantom line per break. It does not: Parley emits exactly
/// `breaks + 1` visual lines, so the collapse was deleting lines the source had written — two blank
/// lines painted as one, and a paragraph of nothing but newlines painted as a single line box. The
/// counts below are the shaper's own answer, checked rather than assumed, and the heights move with
/// them, which is what a round trip through the editable leaf needs.
#[test]
fn a_sources_blank_lines_survive_shaping() {
    let cases = [
        ("", 1usize),
        ("a", 1),
        ("a\n", 2),
        ("a\n\n", 3),
        ("a\n\n\n", 4),
        ("a\nb", 2),
        ("a\n\nb", 3),
        ("\n", 2),
        ("\n\n", 3),
    ];
    for (content, expected) in cases {
        let (lines, _) = shape(content);
        assert_eq!(
            lines, expected,
            "{content:?} shaped to {lines} lines, and the source spells {expected}"
        );
    }
}

/// ...and the height follows, so a deliberate blank line is not free.
#[test]
fn a_blank_line_costs_a_line_of_height() {
    let (_, one) = shape("a");
    let (_, two) = shape("a\n");
    let (_, three) = shape("a\n\n");
    assert!(
        two > one,
        "a trailing newline added no height: {two} vs {one}"
    );
    assert!(
        three > two,
        "a deliberate blank line added no height: {three} vs {two}"
    );
}
