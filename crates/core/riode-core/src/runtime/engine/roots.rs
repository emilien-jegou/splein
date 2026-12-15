// Responsibility: What an engine builds from — the reconciler's roots: mount, replace, switch, and
// the surgical slot replacement a component-scoped reload takes.

use super::imports::*;

use super::Engine;

impl Engine {
    /// Replaces the declarative root node and marks layout dirty.
    ///
    /// A panicking rebuild does not propagate either: the old root is kept,
    /// the error is logged (and visible via [`Engine::last_frame_error`]),
    /// and a full repaint is scheduled. This is the remount half of the
    /// hot-reload story — `frame()` is the per-frame half.
    pub fn set_root(&mut self, element: Element) {
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        let key = element.key();
        // Join-only when a window is already open (reload drain, demo switch); otherwise
        // open and commit our own so remount registrations are sweepable by later reloads.
        // A panicking reconcile closes without committing (drops its partials).
        let joined = self.scheduler.runtime.borrow().build_window_open();
        crate::runtime::frame_trace::event(
            "reload.set_root",
            format_args!("stage=begin joined={joined} key={key:?}"),
        );
        if !joined {
            self.scheduler.runtime.borrow_mut().begin_build_window();
        }
        let outcome = crate::runtime::panic::boundary("set_root", || {
            crate::runtime::frame_trace::event(
                "reload.reconcile",
                format_args!("stage=begin key={key:?}"),
            );
            let mut ctx = crate::dsl::ReconcileCtx::new(
                &self.scheduler.runtime,
                &mut self.scheduler.arena,
                &mut self.scheduler.router,
            );
            reconcile(&mut ctx, Some(self.scheduler.root), element)
        });
        crate::runtime::frame_trace::event(
            "reload.reconcile",
            format_args!("stage=end ok={}", outcome.is_ok()),
        );
        match outcome {
            Ok(root) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(true);
                }
                self.scheduler.arena.bind_key(key, root);
                self.scheduler.root = root;
                self.scheduler.arena.mark_dirty(root, DirtyFlags::LAYOUT);
                self.scheduler.dirty_nodes_this_frame.push(root);
            }
            Err(incident) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(false);
                }
                let msg = incident.message;
                self.last_frame_error = Some(msg);
                let (w, h) = self.presentation.logical_size;
                self.presentation.pending_damage.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(w as f32)
                        .height(h as f32)
                        .build(),
                );
            }
        }
    }

    /// Replaces the whole UI tree for demo/route switching.
    ///
    /// Hot-reload remounts (`set_root`) preserve hook state and tickers on
    /// purpose; a demo switch must not: the old tree's clocks, timers and
    /// memoized signals belong to a UI that no longer exists.
    ///
    /// Two-phase by necessity: component bodies run (and register tickers)
    /// while the replacement tree is *built*, so the epoch bump and hook
    /// clear happen in [`Self::prepare_switch`] *before* building, and this
    /// commits the built tree after. Bumping after the build would retire
    /// the new tree's own just-registered tickers (frozen animation).
    /// Demo-owned `AppExtension`s still need explicit swapping by the caller.
    pub fn switch_root(&mut self, element: Element) {
        // Closes the window `prepare_switch` opened: the incoming tree's registrations tag
        // with its generation, so this commit drops the dead tree's tagged registrations
        // alongside the epoch retire. Called without `prepare_switch`, this is a harmless
        // no-op close and the reconcile stays untracked, as before.
        self.scheduler.runtime.borrow_mut().end_build_window(true);
        self.set_root(element);
        self.request_full_repaint();
    }

    /// Begins a demo switch: retires older-epoch tickers and clears
    /// per-component hook state so the incoming tree mounts genuinely fresh
    /// (no recalled signals, no memoized clocks from a dead tree).
    ///
    /// Call before building the replacement tree, then commit with
    /// [`Self::switch_root`].
    pub fn prepare_switch(&mut self) {
        self.scheduler.runtime.borrow_mut().advance_ticker_epoch();
        let retired_hook_state = self.scheduler.runtime.borrow_mut().clear_hook_state();
        // Hook cells may own Effects whose Drop re-enters this runtime to dispose its subscriber.
        // Release the borrow before dropping those cells.
        drop(retired_hook_state);
        // Opens the build window the boot builds under; `switch_root` closes it. The boot
        // runs component bodies (registering tickers) between the two calls, so the window
        // must span all three — opening here and closing there is the pairing. A stray open
        // window (a previous boot that never committed) is committed first so depth cannot
        // wedge: commit keeps its generation, never drops live registrations.
        if self.scheduler.runtime.borrow().build_window_open() {
            self.scheduler.runtime.borrow_mut().end_build_window(true);
        }
        self.scheduler.runtime.borrow_mut().begin_build_window();
    }

    /// Replaces a single child slot of `parent` with a freshly built element.
    ///
    /// The surgical primitive behind component-scoped reloads: only the named slot is
    /// re-reconciled, so siblings keep their `NodeId`s, layout caches, and state. Panic-safe
    /// like [`Self::set_root`] — a panicking build keeps the previous subtree and records
    /// the error.
    pub fn set_root_at(&mut self, parent: NodeId, slot: usize, element: Element) {
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        // Join-or-open like `set_root`: remount registrations stay sweepable.
        let joined = self.scheduler.runtime.borrow().build_window_open();
        if !joined {
            self.scheduler.runtime.borrow_mut().begin_build_window();
        }
        let outcome = crate::runtime::panic::boundary("set_root_at", || {
            let mut ctx = crate::dsl::ReconcileCtx::new(
                &self.scheduler.runtime,
                &mut self.scheduler.arena,
                &mut self.scheduler.router,
            );
            replace_child(&mut ctx, ChildSlot { parent, slot }, element)
        });
        match outcome {
            Ok(_) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(true);
                }
                self.scheduler.dirty_nodes_this_frame.push(parent);
            }
            Err(incident) => {
                if !joined {
                    self.scheduler.runtime.borrow_mut().end_build_window(false);
                }
                let msg = incident.message;
                self.last_frame_error = Some(msg);
                let (w, h) = self.presentation.logical_size;
                self.presentation.pending_damage.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(w as f32)
                        .height(h as f32)
                        .build(),
                );
            }
        }
    }

    /// Tells the runtime whether the window is focused, so `use_window_focused()` answers.
    ///
    /// Same shape as [`Self::publish_viewport`], and for the same reason: `note_window_focus` hands
    /// back the signal and the write happens outside the borrow.
    pub fn publish_focus(&self, focused: bool) {
        let signal = {
            self.scheduler
                .runtime
                .borrow_mut()
                .note_window_focus(focused)
        };
        if let Some(signal) = signal {
            signal.set(focused);
        }
    }

    /// Tells the runtime what the clipboard now holds, so `use_clipboard().read()` answers.
    ///
    /// Read out of the router and written to the signal, in that order and outside either borrow: a
    /// view reading the signal must never see a payload the router does not have, and `Signal::set`
    /// re-enters the runtime.
    pub(super) fn publish_clipboard(&self) {
        let payload = self.input.pointer.router().clipboard().cloned();
        let signal = { self.scheduler.runtime.borrow().clipboard_slot() };
        if let Some(signal) = signal {
            signal.set(payload);
        }
    }

    /// Publishes what a drag from another application is doing over this window.
    ///
    /// Called by the runner: the window's file-drop events are the platform's, and the runtime is
    /// the only channel a view has. The write happens after the borrow, for the reason
    /// [`Self::publish_viewport`] states — a `Signal::write` re-enters the runtime.
    pub(crate) fn publish_file_drop(&self, state: crate::input::FileDrop) {
        let signal = { self.scheduler.runtime.borrow().file_drop_slot() };
        if let Some(signal) = signal {
            signal.set(state);
        }
    }

    /// Tells the runtime what window it is laying out in, so `use_window_size()` answers.
    ///
    /// The write happens after the borrow: a `Signal::write` re-enters the runtime, so setting the
    /// value inside `note_viewport`'s borrow would panic on the first resize. A satellite has no
    /// viewport of its own to state — see [`Engine`](crate::runtime::Engine)'s `publishes_ambient`.
    pub(super) fn publish_viewport(&self) {
        if !self.publishes_ambient {
            return;
        }
        let (w, h) = self.presentation.logical_size;
        let viewport =
            crate::foundation::Viewport::new(w as f32, h as f32, self.presentation.scale_factor);
        let signal = { self.scheduler.runtime.borrow_mut().note_viewport(viewport) };
        if let Some(signal) = signal {
            signal.set(viewport);
        }
    }
}
