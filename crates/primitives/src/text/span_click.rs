// Responsibility: Span click dispatch — hit-testing a click byte to a styled span's handler (T5.3).

use super::config::{TextConfig, TextSpan};
use super::layout::TextLayout;
use super::leaf::TextLeaf;
use super::selection::caret_at_point;
use riode_core::foundation::Point;
use riode_core::input::ClickInfo;
use riode_core::tree::state::NodeState;
use std::rc::Rc;

/// A styled span's click handler: a `ClickInfo` (window position, burst count),
/// the same payload a group's `on_click` receives.
///
/// A newtype mirroring [`crate::text::TextInput`]: `TextConfig` is `PartialEq`
/// (the reconciler diffs it) and a `dyn Fn` is not — two handlers are "the
/// same" only when they are the same allocation.
///
/// Handlers are never layout: they join neither the shaping cache key
/// ([`SpanKey`](crate::text::cache)) nor any style comparison, so attaching
/// one to a span re-uses the already-shaped layout.
#[derive(Clone)]
pub struct SpanClick(pub Rc<dyn Fn(&ClickInfo)>);

impl PartialEq for SpanClick {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for SpanClick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SpanClick(..)")
    }
}

/// The last span (declaration order) whose range contains `byte` and carries a
/// handler. Overlaps are a caller bug; the later span wins, matching the
/// config's documented cascade.
pub fn handler_at(spans: &[TextSpan], byte: usize) -> Option<&SpanClick> {
    spans
        .iter()
        .rev()
        .find(|span| span.start <= byte && byte < span.end)
        .and_then(|span| span.on_click.as_ref())
}

/// Interprets a click for one text leaf: the local point maps to a byte
/// (`caret_at_point`, the same rule the caret uses), and the span owning that
/// byte fires. A click outside every handled span does nothing.
///
/// `layout` is the leaf's retained shaped layout; `content`/`spans` come from
/// the live config so a re-rendered paragraph dispatches against its own spans.
#[bon::builder]
pub fn dispatch(
    content: &str,
    spans: &[TextSpan],
    layout: &TextLayout,
    local: Point,
    click: &ClickInfo,
) -> bool {
    let byte = caret_at_point(layout, content, local);
    let Some(handler) = handler_at(spans, byte) else {
        return false;
    };
    handler.0(click);
    true
}

/// Protocol: whether any span carries a handler — the leaf's click-target test.
pub fn clickable(config: &TextConfig) -> bool {
    config.spans.iter().any(|span| span.on_click.is_some())
}

/// Protocol: fire the span owning the clicked byte, if any. `state` is the
/// leaf's node state (the retained shaped layout lives in its slot).
#[bon::builder]
pub fn click_at(config: &TextConfig, state: &NodeState, local: Point, click: &ClickInfo) -> bool {
    let Some(layout) = TextLeaf::cached_layout(state) else {
        return false;
    };
    dispatch()
        .content(&config.content)
        .spans(&config.spans)
        .layout(&layout)
        .local(local)
        .click(click)
        .call()
}
