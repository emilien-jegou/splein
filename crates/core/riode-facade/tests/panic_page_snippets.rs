// Responsibility: compile-only pins for the code on the Panic boundaries page.

#![allow(dead_code)]

mod snippets {
    use riode::prelude::*;
    use riode::runtime::incident::Incident;
    use riode::runtime::panic::{boundary, install_surface, PanicSurface};
    use riode_primitives::props::fill;
    use std::sync::Arc;

    /// "Write your own when the surface should match the app."
    ///
    /// The run inside the column is the new child seam doing its job in the page's own
    /// example: `incident.site.boundary` is a `&'static str`, so it becomes the column's
    /// run with the column's typography — no text element to wrap it in.
    struct Labelled;

    impl PanicSurface for Labelled {
        fn render(&self, incident: &Incident) -> Option<Element> {
            Some(
                view! {
                    <col p={8} fill="#2A0F12" text:fs={12} text:color="#FFD9D6">
                        {incident.site.boundary}
                    </col>
                }
                .into_element(),
            )
        }
    }

    /// The two startup lines the page documents: the debug box, then your own surface over it.
    pub fn boot() {
        riode::dev::install_error_box();
        install_surface(Arc::new(Labelled));
    }

    /// "Boundaries are public because an app has entry points the framework cannot see."
    pub fn own_boundary(handle: impl FnOnce()) {
        match boundary("ws-message", handle) {
            Ok(()) => {}
            Err(incident) => eprintln!("{}", incident.headline()),
        }
    }
}
