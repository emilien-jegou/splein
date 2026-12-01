// Responsibility: AppExtension coordinating the code-swap loop and window chrome updates.

use super::builder::BuildRunner;
use super::chrome::HotWindowInfo;
use super::console;
use super::contract::LoadedUiContract;
use super::events::SupervisorEvent;
use super::supervisor::DevSupervisor;
use super::window::ComponentRootFn;
use super::DevConsole;
use crate::app::extension::AppExtension;
use crate::foundation::Color;
use crate::runtime::Engine;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use tracing::instrument;

pub struct ComponentReloadExtension {
    supervisor: DevSupervisor,
    shared_root: Rc<Cell<Option<ComponentRootFn>>>,
    pending_chrome: Option<(HotWindowInfo, String)>,
    applied_chrome: Option<(HotWindowInfo, String)>,
    console: DevConsole,
    pending_reload: Option<(Duration, u64, u64)>,
    pending_event: Option<SupervisorEvent>,
}

impl ComponentReloadExtension {
    pub fn new(runner: Box<dyn BuildRunner>) -> Self {
        Self::with_console(runner, DevConsole::Normal)
    }

    pub fn with_console(runner: Box<dyn BuildRunner>, console: DevConsole) -> Self {
        Self {
            supervisor: DevSupervisor::with_console(runner, console),
            shared_root: Rc::new(Cell::new(None)),
            pending_chrome: None,
            applied_chrome: None,
            console,
            pending_reload: None,
            pending_event: None,
        }
    }

    #[instrument(skip_all)]
    fn apply_library_swap(&mut self, engine: &mut Engine) -> bool {
        let contract = match LoadedUiContract::resolve(self.supervisor.loader()) {
            Ok(c) => c,
            Err(e) => {
                console::reload_failed(
                    self.console,
                    &format!(
                        "Unable to activate updated library: {e}. Previous version remains active."
                    ),
                );
                tracing::debug!("riode: failed to activate hot library: {e}");
                return false;
            }
        };

        self.pending_chrome = Some((contract.window_info, contract.window_title));

        // Inside ComponentReloadExtension::apply_library_swap:

        self.shared_root.set(Some(contract.root));
        let shared = Rc::clone(&self.shared_root);
        engine.set_root_factory(Rc::new(move || shared.get().expect("root installed")()));

        engine.queue_full_reload();
        tracing::debug!(
            "riode: hot-reload code swap installed at {:p}",
            contract.root as *const ()
        );
        true
    }
}

impl AppExtension for ComponentReloadExtension {
    fn on_console_reload(&mut self) -> bool {
        self.supervisor.request_rebuild();
        true
    }

    fn on_idle(&mut self) -> bool {
        let event = self.supervisor.poll();
        latch_event(&mut self.pending_event, event)
    }

    #[cfg(feature = "desktop")]
    fn on_window(&mut self, window: &winit::window::Window, engine: &mut Engine) {
        let Some((info, title)) = self.pending_chrome.take() else {
            return;
        };
        if self.applied_chrome.as_ref() != Some(&(info, title.clone())) {
            let clamped = info.with_clamped_size(1, 1);
            engine.set_background(Color::hex(clamped.background));
            window.set_title(&title);
            _ = window
                .request_inner_size(winit::dpi::LogicalSize::new(clamped.width, clamped.height));
            window.set_visible(true);
            self.applied_chrome = Some((info, title));
        }
    }

    fn on_update(&mut self, engine: &mut Engine) -> bool {
        if let Some((build_time, before_success, before_failure)) = self.pending_reload.as_ref() {
            let stats = engine.hot_reload_stats();
            if stats.reloads_total > *before_success {
                console::reload_succeeded(
                    self.console,
                    *build_time,
                    Duration::from_secs_f64(stats.last_duration_ms / 1000.0),
                );
                self.pending_reload = None;
            } else if stats.reloads_failed > *before_failure {
                console::reload_failed(
                    self.console,
                    "The updated UI could not be rebuilt. Previous version remains active.",
                );
                self.pending_reload = None;
            }
        }

        match self
            .pending_event
            .take()
            .unwrap_or_else(|| self.supervisor.poll())
        {
            SupervisorEvent::LibraryReady => {
                let build_time = self.supervisor.take_build_duration();
                let before = engine.hot_reload_stats();
                let activated = self.apply_library_swap(engine);
                if activated {
                    if let Some(build_time) = build_time {
                        self.pending_reload =
                            Some((build_time, before.reloads_total, before.reloads_failed));
                    }
                }
                activated
            }
            SupervisorEvent::BuildSettled | SupervisorEvent::Building => true,
            SupervisorEvent::BuildFailed { cause, log } => {
                engine.hot_reload_mut().record_build_failure(cause, log);
                true
            }
            SupervisorEvent::Idle => false,
        }
    }
}

fn latch_event(slot: &mut Option<SupervisorEvent>, event: SupervisorEvent) -> bool {
    if matches!(event, SupervisorEvent::Idle) {
        false
    } else {
        *slot = Some(event);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_poll_latches_library_ready_for_update() {
        let mut pending = None;
        assert!(latch_event(&mut pending, SupervisorEvent::LibraryReady));
        assert!(matches!(pending.take(), Some(SupervisorEvent::LibraryReady)));
    }
}
