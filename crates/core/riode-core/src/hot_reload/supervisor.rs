// Responsibility: Pure event-driven state machine coordinating file watching, freshness checks, and compilation.

use super::builder::{read_tail, BuildProcess, BuildRunner, BuildStatus};
use super::depinfo::parse_depinfo;
use super::dylib::DylibReloader;
use super::events::{SupervisorEvent, SupervisorState};
use super::freshness::{decide_freshness, max_mtime_under, FreshDecision};
use super::imports::{console, DevConsole};
use super::noise::is_temp_noise;
use super::watcher::{is_build_trigger, FileWatcher};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const FRESHNESS_INTERVAL: Duration = Duration::from_secs(1);
const DEBOUNCE_INTERVAL: Duration = Duration::from_millis(150);

pub struct DevSupervisor {
    runner: Box<dyn BuildRunner>,
    loader: DylibReloader,
    watcher: FileWatcher,
    active_build: Option<Box<dyn BuildProcess>>,
    build_started: Option<Instant>,
    build_log: PathBuf,
    source_files: Vec<PathBuf>,
    pending_sources: Vec<PathBuf>,
    build_sources: Vec<PathBuf>,
    last_trigger_sources: Option<SystemTime>,
    last_freshness_check: Instant,
    last_change_time: Option<Instant>,
    dirty_during_build: bool,
    initial_build_pending: bool,
    has_failure: bool,
    hot_reload_ready: bool,
    console: DevConsole,
    last_build_duration: Option<Duration>,
}

impl DevSupervisor {
    pub fn new(runner: Box<dyn BuildRunner>) -> Self {
        Self::with_console(runner, DevConsole::Normal)
    }

    pub fn with_console(runner: Box<dyn BuildRunner>, console: DevConsole) -> Self {
        let watch_dir = runner.watch_dir();
        let manifest_path = runner.manifest_path();
        let lib_path = runner.lib_path();

        let mut watcher = FileWatcher::new();
        watcher.watch(&watch_dir);
        watcher.watch(&manifest_path);

        let build_log =
            std::env::temp_dir().join(format!("riode-build-{}.log", std::process::id()));

        Self {
            runner,
            loader: DylibReloader::new(lib_path),
            watcher,
            active_build: None,
            build_started: None,
            build_log,
            source_files: Vec::new(),
            pending_sources: Vec::new(),
            build_sources: Vec::new(),
            last_trigger_sources: None,
            last_freshness_check: Instant::now() - FRESHNESS_INTERVAL,
            last_change_time: None,
            dirty_during_build: false,
            initial_build_pending: true,
            has_failure: false,
            hot_reload_ready: false,
            console,
            last_build_duration: None,
        }
    }

    pub fn take_build_duration(&mut self) -> Option<Duration> {
        self.last_build_duration.take()
    }

    pub fn request_rebuild(&mut self) {
        self.has_failure = false;
        let watch_dir = self.runner.watch_dir();
        if !self.pending_sources.contains(&watch_dir) {
            self.pending_sources.push(watch_dir);
        }
        if self.active_build.is_some() {
            self.dirty_during_build = true;
            self.last_change_time = Some(Instant::now());
        } else {
            self.last_change_time = Some(Instant::now() - DEBOUNCE_INTERVAL);
        }
    }

    pub fn loader(&self) -> &DylibReloader {
        &self.loader
    }

    pub fn poll(&mut self) -> SupervisorEvent {
        let watcher_hit = self.collect_watcher_changes();
        if self.active_build.is_some() {
            if watcher_hit {
                self.dirty_during_build = true;
            }
            return self.poll_active_build();
        }
        if let Some(event) = self.start_initial_build() {
            return event;
        }
        if let Some(event) = self.start_debounced_build() {
            return event;
        }
        if let Some(event) = self.check_source_freshness() {
            return event;
        }
        if self.loader.refresh() {
            self.refresh_source_set();
            self.has_failure = false;
            return SupervisorEvent::LibraryReady;
        }
        SupervisorEvent::Idle
    }

    fn collect_watcher_changes(&mut self) -> bool {
        let sources = self.source_files.clone();
        let changed: Vec<_> = self
            .watcher
            .poll_changed()
            .into_iter()
            .filter(|p| !is_temp_noise(p))
            .filter(|p| is_build_trigger(p, &sources))
            .collect();
        if changed.is_empty() {
            return false;
        }
        {
            tracing::debug!("riode: hot-reload detected changes: {changed:?}");
            self.last_change_time = Some(Instant::now());
            self.has_failure = false;
            for path in changed {
                if !self.pending_sources.contains(&path) {
                    self.pending_sources.push(path);
                }
            }
        }
        true
    }

    fn start_initial_build(&mut self) -> Option<SupervisorEvent> {
        if !self.initial_build_pending {
            return None;
        }
        // Prepare the hot-reload library once at startup even when watcher
        // events and freshness checks report no changes. This is the baseline
        // build that makes future source edits reloadable.
        self.initial_build_pending = false;
        self.last_change_time = None;
        self.spawn_build("initial hot-reload preparation");
        Some(if self.active_build.is_some() {
            SupervisorEvent::Building
        } else {
            SupervisorEvent::Idle
        })
    }

    fn start_debounced_build(&mut self) -> Option<SupervisorEvent> {
        if self.has_failure {
            return None;
        }
        let change_time = self.last_change_time?;
        if change_time.elapsed() < DEBOUNCE_INTERVAL {
            return Some(SupervisorEvent::Building);
        }
        self.last_change_time = None;
        self.spawn_build("sources changed");
        self.active_build
            .is_some()
            .then_some(SupervisorEvent::Building)
    }

    fn check_source_freshness(&mut self) -> Option<SupervisorEvent> {
        // A failed build leaves source mtimes newer than the last loaded
        // library. Do not let the freshness fallback retry that same failure
        // every interval; after failure, wait for a new watcher event.
        if self.has_failure || self.last_freshness_check.elapsed() < FRESHNESS_INTERVAL {
            return None;
        }
        if let Some(max_src) = self.max_source_mtime() {
            let (decision, baseline) = decide_freshness(
                max_src,
                self.last_trigger_sources,
                self.loader.loaded_mtime(),
            );
            self.last_trigger_sources = baseline;
            if decision == FreshDecision::Build {
                self.spawn_build("sources newer than image");
                if self.active_build.is_some() {
                    return Some(SupervisorEvent::Building);
                }
            }
        }
        self.last_freshness_check = Instant::now();
        None
    }

    fn poll_active_build(&mut self) -> SupervisorEvent {
        let Some(build) = self.active_build.as_mut() else {
            return SupervisorEvent::Idle;
        };
        match build.poll_status() {
            Ok(BuildStatus::Running) => {
                console::building(self.console);
                SupervisorEvent::Building
            }
            Ok(BuildStatus::Success) => {
                self.active_build = None;
                let elapsed = self
                    .build_started
                    .take()
                    .map(|t| t.elapsed())
                    .unwrap_or_default();
                self.last_build_duration = Some(elapsed);

                // Load + refresh the source set BEFORE honoring the dirty
                // flag: with no depinfo yet, poll-time "changes" during a
                // first build are indistinguishable from the build's own
                // outputs and must not loop. The refreshed set makes the
                // next dirty verdict authoritative.
                let loaded = self.loader.refresh();
                if loaded {
                    self.refresh_source_set();
                }
                self.hot_reload_ready |= loaded || self.loader.is_loaded();
                if self.dirty_during_build && !self.source_files.is_empty() {
                    self.dirty_during_build = false;
                    for path in self.build_sources.drain(..) {
                        if !self.pending_sources.contains(&path) {
                            self.pending_sources.push(path);
                        }
                    }
                    self.spawn_build("sources changed during build");
                    return SupervisorEvent::Building;
                }
                if loaded {
                    self.build_sources.clear();
                    SupervisorEvent::LibraryReady
                } else {
                    console::finish_build();
                    self.build_sources.clear();
                    self.last_build_duration = None;
                    tracing::debug!("riode: build succeeded but output library unchanged");
                    SupervisorEvent::BuildSettled
                }
            }
            Ok(BuildStatus::Failed { code }) => {
                self.active_build = None;
                let elapsed = self
                    .build_started
                    .take()
                    .map(|t| t.elapsed())
                    .unwrap_or_default();
                self.has_failure = true;
                // A failed build is the recovery boundary: watcher notifications
                // accumulated while Cargo was running can be delayed duplicates
                // of the triggering save. Report this failure once, then wait
                // for a fresh edit instead of immediately compiling the same
                // broken source again.
                self.dirty_during_build = false;
                self.last_change_time = None;
                self.pending_sources.clear();
                let log = read_tail(&self.build_log, 200);
                console::build_failed(self.console, elapsed, &log, &self.build_sources);
                self.build_sources.clear();
                tracing::debug!("riode: hot-reload build failed (exit {code:?})");
                SupervisorEvent::BuildFailed {
                    cause: format!("build failed for {}", self.runner.target_id()),
                    log,
                }
            }
            Err(e) => {
                self.active_build = None;
                self.build_started = None;
                console::reload_failed(self.console, &format!("Unable to read build status: {e}"));
                tracing::debug!("riode: build poll error: {e}");
                SupervisorEvent::BuildSettled
            }
        }
    }

    fn spawn_build(&mut self, reason: &str) {
        if self.active_build.is_none() {
            let preparing_hot_reload = !self.hot_reload_ready;
            let sources = if self.pending_sources.is_empty() {
                vec![self.runner.watch_dir()]
            } else {
                std::mem::take(&mut self.pending_sources)
            };
            match self.runner.spawn_build(&self.build_log, reason) {
                Ok(process) => {
                    self.build_sources = sources;
                    console::build_started(
                        self.console,
                        &self.build_sources,
                        &self.runner.watch_dir(),
                        preparing_hot_reload,
                    );
                    tracing::debug!(
                        "riode: hot-reload building `{}` ({reason}); log: {}",
                        self.runner.target_id(),
                        self.build_log.display()
                    );
                    self.build_started = Some(Instant::now());
                    self.active_build = Some(process);
                }
                Err(e) => {
                    self.pending_sources = sources;
                    self.has_failure = true;
                    console::reload_failed(self.console, &format!("Could not start build: {e}"));
                    tracing::error!(
                        "riode: failed to spawn build for `{}`: {e}",
                        self.runner.target_id()
                    );
                }
            }
        }
    }

    fn max_source_mtime(&self) -> Option<SystemTime> {
        if self.source_files.is_empty() {
            max_mtime_under(&self.runner.watch_dir())
        } else {
            self.source_files
                .iter()
                .filter_map(|f| std::fs::metadata(f).ok()?.modified().ok())
                .max()
        }
    }

    fn refresh_source_set(&mut self) {
        let depinfo = self.runner.lib_path().with_extension("d");
        if let Ok(contents) = std::fs::read_to_string(&depinfo) {
            let files = parse_depinfo(&contents, &self.runner.workspace_root());
            for f in &files {
                self.watcher.watch(f);
            }
            self.source_files = files;
        } else {
            tracing::warn!(
                "riode: unable to read hot-reload depinfo {}",
                depinfo.display()
            );
            self.source_files.clear();
        }
    }

    pub fn state(&self) -> SupervisorState {
        if self.has_failure {
            SupervisorState::Failed
        } else if self.active_build.is_some() {
            SupervisorState::Building
        } else {
            SupervisorState::Watching
        }
    }
}
