// Responsibility: Tests for the component argument manifest's own reading of itself.

use super::ComponentArg;

fn arg(name: &'static str) -> ComponentArg {
    ComponentArg {
        name,
        ty: "f32",
        default: None,
        children: false,
        expand: false,
        grammar: None,
    }
}

/// `is_required` is the question a panel asks before it draws a default, and the three ways to stop
/// being required are distinct: a stated default, the children slot (supplied by nesting), and an
/// `#[prop(expand)]` record (supplied by the call site's attributes, possibly none of them).
#[test]
fn required_means_neither_a_default_nor_an_implicit_source() {
    assert!(arg("volume").is_required(), "no default, nothing implicit");

    assert!(
        !ComponentArg {
            default: Some("0.8"),
            ..arg("volume")
        }
        .is_required(),
        "a stated default"
    );
    assert!(
        !ComponentArg {
            children: true,
            ..arg("children")
        }
        .is_required(),
        "children arrive by nesting"
    );
    assert!(
        !ComponentArg {
            expand: true,
            ..arg("props")
        }
        .is_required(),
        "an expanded record may receive nothing at all"
    );
}
