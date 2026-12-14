// Responsibility: The loop skeleton — which event belongs to whom — driven by any host.

use super::imports::{console, incident, *};
use super::lifecycle::{open_primary, settle};
use super::slots::{Route, Slots};
use super::windows::{self, close, request_all, route, Surroundings};
use super::Runner;

/// One run of an app: the window set, the process-wide state, and what each event means.
///
/// This is the skeleton winit used to own. A host supplies the events ([`HostEvent`]) and answers
/// the four questions core cannot ([`Host`]); every decision about a window is one call out of
/// here, so a second host reuses those decisions instead of writing them again.
pub struct Session {
    /// Everything that is not a window.
    around: Surroundings,
    /// The windows on screen.
    slots: Slots,
}

impl Session {
    pub(crate) fn new(runner: Runner, waker: Waker) -> Self {
        Self {
            around: Surroundings::new(runner, waker),
            slots: Slots::new(),
        }
    }

    /// Acts on one event.
    pub fn event(&mut self, host: &mut dyn Host, event: HostEvent) {
        // Asked before the match, because `Ready` builds the first tree: a `<popup>` declared at
        // startup reconciles inside that call, and it has to know which of its two shapes to lower
        // itself to. One `Cell` write per event is what buys a view that answer.
        self.around
            .boot
            .windows
            .set_popup_surfaces(host.popup_surfaces());
        match event {
            // The one moment a surface may be made.
            HostEvent::Ready => open_primary(&mut self.around, &mut self.slots, host),
            HostEvent::Resumed => request_all(&mut self.slots),
            HostEvent::Wake => {
                windows::console_commands(&mut self.around, host);
                // A worker, a task or a console command woke the loop without naming a window, so
                // which runtime wrote is not knowable here. Drawing every window is the honest
                // answer, and an idle window's frame is a cheap one.
                request_all(&mut self.slots);
            }
            HostEvent::AboutToWait => settle(&mut self.around, &mut self.slots, host),
            HostEvent::Input { surface, event } => {
                route(&mut self.around, &mut self.slots, host, surface, &event);
            }
            // A surface the loop knows is closed the way a close request is, one it never opened
            // (a window somebody else made in this process) is not the loop's to close — and a popup
            // going away is a menu being dismissed, not the page being closed.
            HostEvent::Gone { surface } => match self.slots.route(surface) {
                Some(Route::Window { window, .. }) => {
                    close(&mut self.around, &mut self.slots, host, window);
                }
                Some(Route::Popup(index)) => {
                    // Told before the slot goes: the app is what flips the state that mounted the tag,
                    // and it needs to hear about a dismissal the compositor performed.
                    if let Some(slot) = self.slots.slot_mut(Route::Popup(index)) {
                        slot.note_dismissed();
                    }
                    self.slots.close_popup(index);
                }
                None => {}
            },
            HostEvent::Exiting => {
                console::session_ended();
                // The incident blocks were printed when each failure happened, which may be a
                // scrollback ago; a run that ends silently reads as a clean run.
                if let Some(line) = incident::summary() {
                    tracing::warn!("{line}");
                }
            }
        }
    }
}
