// Responsibility: The reorderable list container.

use std::rc::Rc;

use riode::prelude::*;

use super::drag::{Drag, RowSpec};
use super::row::RowProps;
// The glob carries `Row_attr` (T6.2).
#[allow(unused_imports)]
use super::row::*;

/// The list, whose rows are rebuilt whenever the order signal changes.
pub(super) fn list(drag: Rc<Drag>) -> impl IntoElement {
    let rows = drag.order;
    let items = rows.map({
        let drag = Rc::clone(&drag);
        move |labels| {
            labels
                .into_iter()
                .map(|label| RowSpec::new(label, Rc::clone(&drag)))
                .collect::<Vec<_>>()
        }
    });
    let list_ref = drag.list.clone();

    view! {
        <col key="list" w="fill" h="fill" ref={list_ref}>
            <for (i, spec) in items key={.label.clone()}>
                <Row index={i} spec={spec} />
            </for>
        </col>
    }
}
