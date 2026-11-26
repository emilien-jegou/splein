// Single responsibility: Frame-driven ticker registry letting any owner advance once per frame.

use crate::reactive::id::BuildTag;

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
    fn is_active(&self) -> bool {
        true
    }

    /// Concrete type name for opt-in lifecycle diagnostics.
    fn trace_name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
}

/// Ordered collection of tickers advanced together each frame.
#[derive(Default)]
pub(crate) struct TickerRegistry {
    entries: Vec<(u64, Option<BuildTag>, Box<dyn Ticker>)>,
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
                let (epoch, owner, ticker) = &mut self.entries[index];
                let owner = owner
                    .as_ref()
                    .map(|owner| owner.instance.to_string())
                    .unwrap_or_else(|| "unowned".into());
                let label = format!("ticker:{owner}:{}:epoch={epoch}", ticker.trace_name());
                let _span = tracing::info_span!("ticker", bench_label = label.as_str()).entered();
                ticker.advance(dt)
            } else {
                self.entries[index].2.advance(dt)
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
        crate::runtime::frame_trace::event(
            "ticker.attach",
            format_args!(
                "type={} epoch={} owner={:?} active={} total_before={}",
                ticker.trace_name(),
                epoch,
                owner,
                ticker.is_active(),
                self.entries.len(),
            ),
        );
        self.entries.push((epoch, owner, ticker));
    }

    /// Drops every ticker from an older mount epoch.
    ///
    /// Full-tree replacement (`Engine::switch_root`) retires the previous
    /// demo's clocks, timers and playback drivers: they belong to an
    /// unmounted tree and would otherwise tick (and request frames) forever.
    /// Tickers of the current epoch — including ones registered during the
    /// new tree's first frame — survive.
    pub(crate) fn retire_old(&mut self, epoch: u64) {
        self.entries.retain(|(e, _, _)| *e == epoch);
    }

    /// Retains tickers by ownership predicate. Untagged tickers (registered outside any
    /// build window) always pass — callers decide the fate of tagged ones.
    pub(crate) fn retain_owned(&mut self, keep: impl Fn(Option<&BuildTag>) -> bool) {
        self.entries.retain(|(_, owner, _)| keep(owner.as_ref()));
    }

    /// Settles one reload build: on commit keeps untagged tickers plus this build's own
    /// (older tagged ones belong to superseded builds); on abort drops exactly this
    /// build's registrations and keeps everything else.
    pub(crate) fn sweep_build(&mut self, gen: u64, commit: bool) {
        let before = self.entries.len();
        self.entries.retain(|(_, owner, ticker)| {
            let keep = match owner {
                None => true,
                Some(tag) => {
                    if commit {
                        tag.gen == gen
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
                        ticker.trace_name(),
                        owner,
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
        self.entries.iter().any(|(_, _, t)| t.is_active())
    }
}
