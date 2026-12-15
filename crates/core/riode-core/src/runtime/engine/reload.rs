// Responsibility: The hot-reload half of an engine — queued rebuilds, the factory slot, and the
// drain that turns a request into a rebuilt tree at the head of a frame.

use std::time::Duration;

use super::imports::*;

use super::Engine;

impl Engine {
    /// Installs (or swaps) the root factory re-run on every hot-reload.
    ///
    /// `AppConfig::run` installs the app's root builder; a dylib host swaps in a fresh
    /// factory after its reloader reports a new library. See [`crate::hot_reload`].
    pub fn set_root_factory(&mut self, factory: SharedFactory) {
        self.hot_reload.set_root_factory(factory);
    }

    /// Queues a state-preserving full rebuild for the start of the next frame.
    ///
    /// The root factory re-runs under the same stable `"root"` hook scope, so every
    /// `use_signal`, `Transition::bind`, and ticker survives. The reconciler then patches
    /// only what changed. No-op without a factory (recorded in stats as a failure).
    pub fn queue_full_reload(&mut self) {
        self.hot_reload.queue_full_reload();
    }

    /// Queues a reload scoped to one stable component identity.
    ///
    /// Resolves to a root rebuild reported under that identity — the reconciler still
    /// patches only what changed, so scoping is about reporting, not cost.
    pub fn queue_component_reload(&mut self, instance: impl AsRef<str>) {
        self.hot_reload.queue_component_reload(instance);
    }

    /// Cumulative hot-reload telemetry.
    pub fn hot_reload_stats(&self) -> HotReloadStats {
        self.hot_reload.stats().clone()
    }

    /// Direct access to the hot-reload orchestrator (watcher registration, factory swap).
    pub fn hot_reload_mut(&mut self) -> &mut HotReload {
        &mut self.hot_reload
    }

    /// Direct read access to the hot-reload orchestrator.
    pub fn hot_reload(&self) -> &HotReload {
        &self.hot_reload
    }

    /// describes what the reload frame actually did.
    #[cfg(feature = "hot-reload")]
    pub(super) fn drain_hot_reload(&mut self) -> Option<ReloadReport> {
        self.hot_reload.drain_build_notes();
        let watched_changed = self.hot_reload.drain_watcher();
        if !watched_changed.is_empty() {
            // The paths are the only explanation of *why* this frame rebuilds.
            tracing::debug!("riode: hot reload queued by {watched_changed:?}");
        }
        let targets = self.hot_reload.take_collapsed_pending()?;
        let t0 = std::time::Instant::now();
        let mut report = ReloadReport {
            reloaded: targets,
            duration: Duration::ZERO,
            error: None,
            laid_out: false,
            nodes_dirtied: 0,
            damage_rects: 0,
        };
        let Some(factory) = self.hot_reload.root_factory() else {
            report.error =
                Some("no root factory installed; call Engine::set_root_factory".to_string());
            report.duration = t0.elapsed();
            tracing::warn!(
                "riode: hot-reload requested ({})",
                report.error.as_deref().unwrap_or("")
            );
            self.hot_reload.record_report(&report);
            return None;
        };
        let _ambient = crate::reactive::ambient_guard(&self.runtime());
        // Generation-scoped build window: everything the factory registers tags with this
        // generation. Commit keeps it and drops superseded twins; abort drops exactly the
        // failed build's registrations and keeps the live tree's.
        let build_gen = self.scheduler.runtime.borrow_mut().begin_build_window();
        crate::runtime::frame_trace::event(
            "reload.build",
            format_args!("stage=begin generation={build_gen}"),
        );
        let outcome = crate::runtime::panic::boundary("hot_reload", || {
            let cx = Cx::new(self.scheduler.runtime.clone());
            crate::runtime::frame_trace::event(
                "reload.factory",
                format_args!("stage=begin generation={build_gen}"),
            );
            let element = cx.enter_keyed("root", || factory());
            crate::runtime::frame_trace::event(
                "reload.factory",
                format_args!("stage=end generation={build_gen}"),
            );
            element
        });
        match outcome {
            Ok(element) => {
                // Before/after IR for human diffing: the previous reload's tree
                // against this one's. DEBUG-gated (a tree walk per reload frame);
                // the per-node reconcile lines say what differed against retained
                // state, these two say what the factory produced.
                if tracing::enabled!(tracing::Level::DEBUG) {
                    tracing::debug!(
                        "riode: hot-reload tree before:\n{}",
                        self.hot_reload
                            .last_tree_summary()
                            .unwrap_or("<first build>")
                    );
                    let after = element.summarize();
                    tracing::debug!("riode: hot-reload tree after:\n{after}");
                    self.hot_reload.set_last_tree_summary(after);
                }
                self.set_root(element);
                crate::runtime::frame_trace::event(
                    "reload.build",
                    format_args!("stage=commit_begin generation={build_gen}"),
                );
                self.scheduler.runtime.borrow_mut().end_build_window(true);
                crate::runtime::frame_trace::event(
                    "reload.build",
                    format_args!("stage=commit_end generation={build_gen}"),
                );
                report.duration = t0.elapsed();
                tracing::info!(
                    "riode: hot-reload rebuilt [{}] in {:.1}ms",
                    report.reloaded.join(", "),
                    report.duration.as_secs_f64() * 1000.0
                );
                Some(report)
            }
            Err(incident) => {
                self.scheduler.runtime.borrow_mut().end_build_window(false);
                // The boundary printed the incident; the reload report is where this build's
                // failure is recorded, so nothing is restated here.
                let msg = incident.message;
                self.staged_reload_error = Some(msg.clone());
                report.error = Some(msg);
                report.duration = t0.elapsed();
                self.hot_reload.record_report(&report);
                let (w, h) = self.presentation.logical_size;
                self.presentation.pending_damage.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(w as f32)
                        .height(h as f32)
                        .build(),
                );
                None
            }
        }
    }
}
