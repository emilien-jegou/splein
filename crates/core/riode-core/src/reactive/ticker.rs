// Single responsibility: Frame-driven ticker registry letting any owner advance once per frame.

use crate::reactive::id::BuildTag;
use crate::reactive::scope_identity::ScopeIdentity;
use rustc_hash::FxHashSet;

/// A unit of work that runs once per frame while the runtime is ticking.
///
/// Implementors live outside the reactive layer (animation adapters, clocks, timers) and
/// only ever touch signals, so the registry stays independent of the UI tree.
pub trait Ticker: 'static {
    /// Advances by `dt` seconds, returning whether this ticker should be retained.
    ///
    /// Returning `false` retires the ticker after this call; the frame loop then stops
    /// asking for redraws on its behalf.
    fn advance(&mut self, dt: f32) -> bool;

    /// Whether this ticker still wants frames.
    ///
    /// Asked from inside `has_active_tickers`, which holds the runtime's `RefCell` — so this must
    /// read only the ticker's own state. A `Signal::get` here borrows the runtime mutably and panics
    /// (`RefCell already borrowed`, an appendage to the frame that looked like a scroll bug); a value
    /// the ticker publishes into a signal therefore needs a mirror beside it, a `Cell` or a field,
    /// for this question.
    fn is_active(&self) -> bool {
        true
    }

    /// Concrete type name for opt-in lifecycle diagnostics.
    fn trace_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// One registered ticker, with everything that can retire it.
struct Entry {
    /// Mount epoch: full-tree replacement retires older ones wholesale.
    epoch: u64,
    /// The reload build that registered it, if any — swept when that build settles.
    build: Option<BuildTag>,
    /// The mounted scope that owns it, if it named one.
    ///
    /// Separate from `build` on purpose. A build tag answers "which reload generation", which is
    /// only meaningful inside a build window; this answers "which component", which every ticker
    /// registered from a hook body can name. A repeating timer outliving the component that asked
    /// for it is the case: the component is gone, the build generation that registered it is still
    /// the current one, and only the scope says whose clock this is.
    scope: Option<ScopeIdentity>,
    ticker: Box<dyn Ticker>,
}

/// Ordered collection of tickers advanced together each frame.
#[derive(Default)]
pub(crate) struct TickerRegistry {
    entries: Vec<Entry>,
}

impl TickerRegistry {
    /// Advances every ticker, retiring the ones that report completion.
    pub(crate) fn tick(&mut self, dt: f32) {
        if self.entries.is_empty() {
            return;
        }
        let mut index = 0;
        while index < self.entries.len() {
            let keep = if crate::runtime::frame_profile::enabled() {
                let entry = &mut self.entries[index];
                let owner = entry
                    .build
                    .as_ref()
                    .map(|owner| owner.instance.to_string())
                    .unwrap_or_else(|| "unowned".into());
                let label = format!(
                    "ticker:{owner}:{}:epoch={}",
                    entry.ticker.trace_name(),
                    entry.epoch
                );
                let _span = tracing::info_span!("ticker", bench_label = label.as_str()).entered();
                entry.ticker.advance(dt)
            } else {
                self.entries[index].ticker.advance(dt)
            };
            if keep {
                index += 1;
            } else {
                self.entries.swap_remove(index);
            }
        }
    }

    /// Registers a ticker under the given mount epoch, tagged with its reload build, if any.
    pub(crate) fn push(&mut self, epoch: u64, owner: Option<BuildTag>, ticker: Box<dyn Ticker>) {
        self.push_scoped(epoch, owner, None, ticker);
    }

    /// Registers a ticker that names the mounted scope it belongs to.
    ///
    /// The scope is what lets an unmount take its clocks with it: see [`Self::retire_scope`].
    pub(crate) fn push_scoped(
        &mut self,
        epoch: u64,
        build: Option<BuildTag>,
        scope: Option<ScopeIdentity>,
        ticker: Box<dyn Ticker>,
    ) {
        crate::runtime::frame_trace::event(
            "ticker.attach",
            format_args!(
                "type={} epoch={} owner={:?} scope={:?} active={} total_before={}",
                ticker.trace_name(),
                epoch,
                build,
                scope,
                ticker.is_active(),
                self.entries.len(),
            ),
        );
        self.entries.push(Entry {
            epoch,
            build,
            scope,
            ticker,
        });
    }

    /// Drops every ticker from an older mount epoch.
    ///
    /// Full-tree replacement (`Engine::switch_root`) retires the previous
    /// demo's clocks, timers and playback drivers: they belong to an
    /// unmounted tree and would otherwise tick (and request frames) forever.
    /// Tickers of the current epoch — including ones registered during the
    /// new tree's first frame — survive.
    pub(crate) fn retire_old(&mut self, epoch: u64) {
        self.entries.retain(|entry| entry.epoch == epoch);
    }

    /// Retains tickers by ownership predicate. Untagged tickers (registered outside any
    /// build window) always pass — callers decide the fate of tagged ones.
    pub(crate) fn retain_owned(&mut self, keep: impl Fn(Option<&BuildTag>) -> bool) {
        self.entries.retain(|entry| keep(entry.build.as_ref()));
    }

    /// Drops every ticker owned by `root` or a scope nested inside it, answering how many went.
    ///
    /// Called when a scope is disposed, which is the only moment that knows a component is never
    /// coming back. A ticker that named no scope stays: the registry cannot attribute it, and
    /// guessing would retire a clock another owner is still driving.
    pub(crate) fn retire_scope(&mut self, root: &ScopeIdentity) -> usize {
        let before = self.entries.len();
        self.entries.retain(|entry| match &entry.scope {
            Some(scope) => !scope.is_descendant_of(root),
            None => true,
        });
        before - self.entries.len()
    }

    /// Every registered ticker's build tag, for the sweep that has to know what this window rebuilt.
    pub(crate) fn owners(&self) -> impl Iterator<Item = &BuildTag> {
        self.entries.iter().filter_map(|entry| entry.build.as_ref())
    }

    /// Settles one reload build: on commit keeps untagged tickers, this build's own, and older ones
    /// whose instance did not build again in this window — a clock belonging to a tree that is still
    /// standing, which is what a first mount adopts. On abort it drops exactly this build's
    /// registrations and keeps everything else.
    pub(crate) fn sweep_build(&mut self, gen: u64, commit: bool, keep_older: &FxHashSet<Box<str>>) {
        let before = self.entries.len();
        self.entries.retain(|entry| {
            let keep = match &entry.build {
                None => true,
                Some(tag) => {
                    if commit {
                        tag.gen == gen || keep_older.contains(tag.instance.as_str())
                    } else {
                        tag.gen != gen
                    }
                }
            };
            if !keep {
                crate::runtime::frame_trace::event(
                    "ticker.sweep_drop",
                    format_args!(
                        "type={} owner={:?} build_gen={} commit={}",
                        entry.ticker.trace_name(),
                        entry.build,
                        gen,
                        commit,
                    ),
                );
            }
            keep
        });
        crate::runtime::frame_trace::event(
            "ticker.sweep",
            format_args!(
                "build_gen={} commit={} dropped={} remaining={}",
                gen,
                commit,
                before - self.entries.len(),
                self.entries.len(),
            ),
        );
    }

    /// Moves `other`'s tickers to the front of this registry, preserving their order.
    pub(crate) fn prepend(&mut self, other: TickerRegistry) {
        if other.entries.is_empty() {
            return;
        }
        let mut merged = other.entries;
        merged.append(&mut self.entries);
        self.entries = merged;
    }

    /// Takes every ticker out, for a session that is going away.
    ///
    /// Returned rather than dropped: a ticker owns the cell that registered it, and that cell owns an
    /// element handle, so dropping one can re-enter the runtime.
    pub(crate) fn take_all(&mut self) -> Vec<Box<dyn Ticker>> {
        std::mem::take(&mut self.entries)
            .into_iter()
            .map(|entry| entry.ticker)
            .collect()
    }

    /// Whether the registry holds no tickers.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of registered tickers. Tests and diagnostics only.
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether any registered ticker still wants frames.
    pub(crate) fn has_active(&self) -> bool {
        self.entries.iter().any(|entry| entry.ticker.is_active())
    }
}
