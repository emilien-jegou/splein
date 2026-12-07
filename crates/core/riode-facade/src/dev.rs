// Responsibility: The debug error surface — what a failed component mounts so the hole in the
// layout names its own bug.

use crate::prelude::view;
use riode_core::dsl::{Element, IntoElement as _};
use riode_core::runtime::incident::Incident;
use riode_core::runtime::panic::{install_surface, PanicSurface};
use riode_primitives::props::fill;
use std::sync::Arc;

// The rest of the developer surface, forwarded: core's `dev` module owns the console, the
// tracing setup it selects and the timeline scrubber, and this module is the name an app
// already reaches for. Without the forward the glob below loses the whole module, because a
// local `dev` shadows the re-exported one.
pub use riode_core::dev::{
    console, init_dev_logging, DevConsole, DevScrubber, ScrubberLayout, ScrubberMetrics, TrackView,
};

/// A box naming the failure, mounted in the slot of a component that panicked.
///
/// The engine files the incident and keeps the app alive; this is what the *screen*
/// does with it, so a panic costs a box that says which component died, what it
/// said, and where — instead of a hole the developer has to find by reading stderr.
pub struct ErrorBox;

impl PanicSurface for ErrorBox {
    fn render(&self, incident: &Incident) -> Option<Element> {
        Some(build(incident))
    }
}

/// Installs [`ErrorBox`] for the rest of the process — debug builds only.
///
/// One line at startup, beside the tracing subscriber:
///
/// ```rust,no_run
/// riode::dev::install_error_box();
/// ```
///
/// A release build installs nothing: a shipped app does not paint its own bugs on
/// screen, it keeps the frame and says so in the log.
pub fn install_error_box() {
    if cfg!(debug_assertions) {
        install_surface(Arc::new(ErrorBox));
    }
}

/// The three lines the box shows: what failed, what it said, and where.
fn rows(incident: &Incident) -> (String, String, String) {
    let repeats = if incident.count > 1 {
        format!(" ×{}", incident.count)
    } else {
        String::new()
    };
    (
        format!("{} panicked{repeats}", incident.site.boundary),
        incident.message.clone(),
        incident.site.location.clone(),
    )
}

/// The box itself: a plate owning three rows.
///
/// A row is a `<text>` element rather than the ghost-text shorthand
/// (`<col text:fs=12>{row}</col>`) because the shorthand carries one typography per
/// *container*, and these three rows differ in size, weight and ink. It does take a computed
/// child — an owned `String`, a signal, or a holed literal all lower to the container's own run
/// (`riode-elements`' `group::splice_tests` proves it) — so a single-style box is four lines.
fn build(incident: &Incident) -> Element {
    let (title, message, location) = rows(incident);
    view! {
        <col gap=4 p=10 fill="#2A0F12">
            <text fs=13 fw=600 color="#FF7A70">{title}</text>
            <text fs=12 color="#FFD9D6">{message}</text>
            <text fs=11 color="#C9938E">{location}</text>
        </col>
    }
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::runtime::incident::Site;

    fn incident(count: usize) -> Incident {
        let site = Site {
            boundary: "Card",
            chain: "frame > reconcile > Card".to_string(),
            origin: "src/view.rs:71:5".to_string(),
            location: "src/view.rs:88:9".to_string(),
            thread: "main".to_string(),
        };
        let mut incident = Incident::panic(site, "called `Option::unwrap()` on a `None` value");
        incident.count = count;
        incident
    }

    #[test]
    fn the_box_names_the_component_the_message_and_where() {
        let (title, message, location) = rows(&incident(1));
        assert_eq!(title, "Card panicked");
        assert_eq!(message, "called `Option::unwrap()` on a `None` value");
        assert_eq!(location, "src/view.rs:88:9");
    }

    /// One box, `×412`, not one box per frame.
    #[test]
    fn a_repeat_carries_its_count() {
        let (title, _, _) = rows(&incident(412));
        assert_eq!(title, "Card panicked ×412");
    }

    #[test]
    fn a_surface_builds_an_element() {
        assert!(ErrorBox.render(&incident(1)).is_some());
    }
}
