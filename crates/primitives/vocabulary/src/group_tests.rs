// Responsibility: Verifies the join between the shared property table and the `w`/`h` size props —
// which is `schema::props`'s answer now, asked here to prove the join still holds.

use super::*;
use super::super::{group_grammar, Grammar};

/// `w` and `h` are not table rows: they carry their own vocabulary (`fill`, `fit`, `100vw`), so the
/// two questions that need "is there a grammar?" have to ask both sources.
#[test]
fn the_size_props_answer_beside_the_table() {
    for name in ["w", "h"] {
        assert!(group_builtin(name), "`{name}` is built in");
        assert_eq!(group_grammar(name), Some(Grammar::Sized), "`{name}` takes a grammar");
        let conditional = conditional_group_property(name).expect("a size may be conditional");
        assert_eq!(conditional.setter, name);
        assert!(conditional.takes_value);
    }
    // A table row still answers through the join. `p` is builtin *and* literal; `fill` is literal
    // only — the paint grammar is decided at build time and the element does not re-implement it.
    assert_eq!(group_grammar("p"), Some(Grammar::Group));
    assert!(group_builtin("p"));
    assert_eq!(group_grammar("fill"), Some(Grammar::Group));
    assert!(!group_builtin("fill"));
    assert!(conditional_group_property("shadow").is_none());
    // A name neither source knows is nothing.
    assert_eq!(group_grammar("nonsense"), None);
    assert!(!group_builtin("nonsense"));
}

/// A name that moved into another spelling is refused with the spelling named.
///
/// The refusal is the only place the migration can be explained while the author is looking at the
/// attribute; a row that quietly became `None` would fall through to "not a prop on `<g>`", which
/// is true about the wrong problem.
#[test]
fn a_retired_longhand_names_its_replacement() {
    // `grow` is the size's weight now: the two were already one layout, and the number belongs in
    // the attribute the reader is looking at.
    assert_eq!(
        super::super::removed_longhand("row", "grow"),
        Some("`w=\"fill(2)\"`")
    );
    // A tag that states no size has no `w=` to point at.
    assert_eq!(super::super::removed_longhand("img", "grow"), None);
    // `shrink` was a factor where the model has a floor: the box that must not give way states a
    // minimum, and the refusal names it rather than leaving the author with "not a prop".
    assert_eq!(
        super::super::removed_longhand("row", "shrink"),
        Some("`min-w=`/`min-h=` (the box's own floor), or `w=\"clamp(240, fill, 480)\"`")
    );
}

/// The paint slot's retired names stay retired. `material`, `overlay` and `effect` were stage arrays
/// and closures in the macro's lowerer with no row behind them, so nothing could reach the branch
/// that read them; the lowerer now refuses them with a message naming `fill=`. This is the other
/// half of that guard: a row added for one of them would re-open the spelling the refusal closes.
#[test]
fn the_retired_paint_slot_names_are_not_props() {
    for name in ["material", "overlay", "effect"] {
        assert_eq!(group_grammar(name), None, "`{name}` was retired");
        assert!(!group_builtin(name), "`{name}` was retired");
        assert!(conditional_group_property(name).is_none(), "`{name}` was retired");
    }
    assert_eq!(group_grammar("fill"), Some(Grammar::Group), "`fill` is the slot");
}
