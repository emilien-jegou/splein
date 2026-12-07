// Responsibility: Verifies the join between the shared property table and the `w`/`h` size props.

use super::*;

/// `w` and `h` are not table rows: they carry their own vocabulary (`fill`, `fit`, `100vw`), so the
/// two questions that need "is there a grammar?" have to ask both sources.
#[test]
fn the_size_props_answer_beside_the_table() {
    for name in ["w", "h"] {
        assert!(group_builtin(name), "`{name}` is built in");
        assert!(group_literal_property(name), "`{name}` takes a grammar");
        let conditional = conditional_group_property(name).expect("a size may be conditional");
        assert_eq!(conditional.setter, name);
        assert!(conditional.takes_value);
    }
    // A table row still answers through the join. `p` is builtin *and* literal; `fill` is literal
    // only — the paint grammar is decided at build time and the element does not re-implement it.
    assert!(group_literal_property("p"));
    assert!(group_builtin("p"));
    assert!(group_literal_property("fill"));
    assert!(!group_builtin("fill"));
    assert!(conditional_group_property("shadow").is_none());
    // A name neither source knows is nothing.
    assert!(!group_literal_property("nonsense"));
    assert!(!group_builtin("nonsense"));
}

/// The paint slot's retired names stay retired. `material`, `overlay` and `effect` were stage arrays
/// and closures in the macro's lowerer with no row behind them, so nothing could reach the branch
/// that read them; the lowerer now refuses them with a message naming `fill=`. This is the other
/// half of that guard: a row added for one of them would re-open the spelling the refusal closes.
#[test]
fn the_retired_paint_slot_names_are_not_props() {
    for name in ["material", "overlay", "effect"] {
        assert!(!group_literal_property(name), "`{name}` was retired");
        assert!(!group_builtin(name), "`{name}` was retired");
        assert!(conditional_group_property(name).is_none(), "`{name}` was retired");
    }
    assert!(group_literal_property("fill"), "`fill` is the slot");
}
