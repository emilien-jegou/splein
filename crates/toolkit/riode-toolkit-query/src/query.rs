// Responsibility: use_query — the keyed read, its policies, and its handle.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use riode_core::reactive::computed::Computed;
use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::spawn_task;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{
    clock_of, use_cell, use_runtime, Cancel, ClockSlot, Equality, HookError, HookResult, Key, Same,
};

use crate::client::use_query_client;
use crate::entry::FlightSlot;
use crate::flight::{Fetch, Flight};
use crate::persist::PersistPlan;
use crate::policy::Refetch;
use crate::retry::Retry;
use crate::status::QueryStatus;

/// A keyed, cached read.
///
/// Two call sites with an equal key read the same signals, so the second one
/// costs nothing: no request, no allocation, no second copy of the value.
pub fn use_query<K: Key + Send>(key: K) -> UseQuery<K> {
    UseQuery { key }
}

/// The first step of [`use_query`]; `.fetch(..)` supplies the work.
pub struct UseQuery<K: Key + Send> {
    key: K,
}

impl<K: Key + Send> UseQuery<K> {
    /// Attaches the work and returns the policy builder.
    pub fn fetch<T, F>(self, fetch: F) -> UseQueryCall<K, T>
    where
        T: Clone + Send + 'static,
        F: Fn(&K, &Cancel) -> HookResult<T> + Send + Sync + 'static,
    {
        UseQueryCall {
            key: self.key,
            fetch: Arc::new(fetch),
            stale_after: Duration::ZERO,
            gc_after: crate::entry::DEFAULT_GC_AFTER,
            retry: Retry::never(),
            keep_previous: false,
            enabled: None,
            refetch: None,
            persist: None,
        }
    }
}

/// The policy builder, finished by [`UseQueryCall::call`].
pub struct UseQueryCall<K: Key + Send, T: Clone + Send + 'static> {
    key: K,
    fetch: Fetch<K, T>,
    stale_after: Duration,
    gc_after: Duration,
    retry: Retry,
    keep_previous: bool,
    enabled: Option<Rc<dyn Fn() -> bool>>,
    refetch: Option<Refetch>,
    persist: Option<PersistPlan<K, T>>,
}

impl<K: Key + Send + 'static, T: Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static>
    UseQueryCall<K, T>
{
    /// Keeps this read across restarts, in the client's attached store scope.
    ///
    /// Per call site, not per cache: whether a query should survive a restart is a question only the code
    /// that wrote it can answer — a search-as-you-type cache surviving a reboot is a privacy problem, not
    /// a performance win. A restored value keeps its **original age**, so `stale_after` decides whether it
    /// is served or refreshed behind; `max_age` on the persister decides whether it is loaded at all.
    ///
    /// Requires `T: Serialize + DeserializeOwned`, and requires nothing of any other query: the bound is
    /// spent here rather than on [`UseQueryCall`] itself.
    pub fn persist(mut self) -> Self {
        self.persist = Some(PersistPlan::of(&self.key));
        self
    }
}

impl<K: Key + Send, T: Clone + Send + 'static> UseQueryCall<K, T> {
    /// How long a landed value is served without refetching. Default: zero, so
    /// a mount always revalidates.
    pub fn stale_after(mut self, window: Duration) -> Self {
        self.stale_after = window;
        self
    }

    /// How long the cached value is kept after the last call site stops reading this key.
    ///
    /// Default five minutes. This is *not* freshness: `stale_after` decides when a value must be
    /// revalidated, and an entry nobody reads is not revalidated at all — it is dropped, and the next
    /// mount is a cold fetch. A long window is what makes going back to a screen feel instant; a short
    /// one is what keeps a bar open for a week from remembering every key it ever showed.
    pub fn gc_after(mut self, window: Duration) -> Self {
        self.gc_after = window;
        self
    }

    /// How a failed fetch is retried.
    pub fn retry(mut self, retry: Retry) -> Self {
        self.retry = retry;
        self
    }

    /// A gate: while the closure is false the query is idle and does not fetch.
    ///
    /// The closure's own reads are the subscription, so a dependent query wakes
    /// when its input appears without any scheduler behind it.
    pub fn when(mut self, enabled: impl Fn() -> bool + 'static) -> Self {
        self.enabled = Some(Rc::new(enabled));
        self
    }

    /// Revalidates when the window comes back, on an interval, or on a trigger of the caller's own.
    ///
    /// One policy per call site, because two ways of saying "fetch again" on one key is a policy
    /// disagreement, not a feature. `Refetch::When` is the general door: a connectivity signal lives in
    /// `riode-toolkit-net` and a config flag lives in the app, and this crate has no business depending
    /// on either to watch one.
    pub fn refetch(mut self, policy: Refetch) -> Self {
        self.refetch = Some(policy);
        self
    }

    /// [`refetch`](Self::refetch) with `Refetch::OnFocus`.
    pub fn refetch_on_focus(self) -> Self {
        self.refetch(Refetch::OnFocus)
    }

    /// [`refetch`](Self::refetch) with `Refetch::Every`.
    pub fn refetch_every(self, window: Duration) -> Self {
        self.refetch(Refetch::Every(window))
    }

    /// [`refetch`](Self::refetch) with `Refetch::When`: revalidate when `trigger` turns true.
    pub fn refetch_when(self, trigger: impl Fn() -> bool + 'static) -> Self {
        self.refetch(Refetch::When(Rc::new(trigger)))
    }

    /// Keeps the previous key's value on screen while the new key fetches.
    pub fn keep_previous(mut self) -> Self {
        self.keep_previous = true;
        self
    }

    /// Reads this key, one flight at a time.
    pub fn call(self) -> Query<T> {
        let runtime = use_runtime();
        let clock: ClockSlot = ClockSlot::clone(&clock_of(&runtime));
        let client = use_query_client();

        let entry = client.entry::<K, T>(
            &runtime,
            self.key.clone(),
            self.stale_after,
            self.gc_after,
        );
        if entry.gc_after.get() != self.gc_after {
            tracing::warn!(
                target: "riode::toolkit",
                key = ?self.key,
                first = ?entry.gc_after.get(),
                second = ?self.gc_after,
                "two call sites asked for different gc_after on one key; the first wins"
            );
        }
        // The claim on the entry, held by the *scope* rather than by this build: the cell is recalled
        // across rebuilds, so a rebuild does not release and retake it, and the scope's teardown is
        // what lets go. That is the moment the eviction window starts counting. The value is not read
        // here — holding it *is* the point — so it lives in the slot and nowhere else.
        let _observer = use_cell(|| entry.observe());
        if entry.stale_after != self.stale_after {
            tracing::warn!(
                target: "riode::toolkit",
                key = ?self.key,
                first = ?entry.stale_after,
                second = ?self.stale_after,
                "two call sites asked for different stale_after on one key; the first wins"
            );
        }

        // Derived, not a stored flag: invalidation writes `updated_at` from
        // wherever it runs, and a `Computed` over it is how every call site
        // observes that without the client knowing its readers.
        let stale = {
            let updated_at = entry.updated_at;
            let clock = clock.clone();
            let window = entry.stale_after;
            Computed::new(Rc::clone(&runtime), move || match updated_at.get() {
                None => true,
                Some(at) => clock.elapsed_since(at) > window,
            })
        };
        // The value this call site last saw. Kept *here* rather than written
        // into the entry: an entry is shared by key, so publishing the previous
        // key's value through it would show key A's data to every reader of key
        // B — and the cache would hand it back long after A was gone.
        let previous: Rc<RefCell<Option<T>>> = use_cell(|| None);
        let carried = if self.keep_previous && entry.data.get().is_none() {
            previous.borrow().clone()
        } else {
            None
        };

        let data = entry.data;
        let status = entry.status;
        let fetching = entry.fetching;
        let error = entry.error;
        let updated_at = entry.updated_at;

        if self.keep_previous {
            let previous = Rc::clone(&previous);
            use_effect(move || {
                // Only a value that actually landed is worth carrying. This runs
                // eagerly on the rebuild that a new key causes, so writing `None`
                // here would blank the fallback on the very frame it is for.
                let value = data.get();
                if value.is_some() {
                    *previous.borrow_mut() = value;
                }
                Box::new(|| {}) as Teardown
            });
        }

        // Recalled, not reallocated: a rebuild between a fetch and a cancel must
        // find the live flight, or `cancel` silently cancels nothing. The flight
        // itself lives in the entry, so a rebuild cannot lose track of it either.
        let slot = entry.flight();
        // This call site's identity, stable across rebuilds: the cell holds one
        // allocation and every build takes a handle to it, so `Rc::ptr_eq` is the
        // ownership test. Two readers of one key cannot mistake themselves for
        // each other — the bug a shared `fetching` signal could not see.
        let owner_cell: Rc<RefCell<Rc<()>>> = use_cell(|| Rc::new(()));
        let owner = Rc::clone(&owner_cell.borrow());
        let flight = Flight {
            runtime: Rc::clone(&runtime),
            clock: clock.clone(),
            fetch: self.fetch,
            key: self.key.clone(),
            schedule: self.retry.schedule(),
            flight: Rc::clone(&slot),
            owner: Rc::clone(&owner),
            data,
            status,
            fetching,
            error,
            updated_at,
        };
        let fire = flight.arm();
        if let Some(policy) = &self.refetch {
            policy.arm(Rc::clone(&fire));
        }

        if let Some(plan) = &self.persist {
            match client.persister() {
                // Restore *before* anything arms: a cold start publishes what the last run had, and the
                // fetch that follows is a revalidation rather than the first frame's spinner.
                Some(persister) if (plan.allows)(&persister) => {
                    if entry.data.get().is_none() {
                        (plan.restore)(&persister, &entry);
                    }
                    let persister = Rc::clone(&persister);
                    let save = Rc::clone(&plan.save);
                    let saved_entry = Rc::clone(&entry);
                    // What was last written, so the effect is a write *on change* rather than one per
                    // build. Seeded with the current stamp for the same reason: a value restored this
                    // build must not be written straight back, or its age would reset every launch and
                    // `max_age` would never expire anything.
                    let written = use_cell(move || updated_at.get());
                    use_effect(move || {
                        let at = updated_at.get();
                        if at.is_some() && at != *written.borrow() {
                            *written.borrow_mut() = at;
                            (save)(&persister, &saved_entry);
                        }
                        Box::new(|| {}) as Teardown
                    });
                }
                Some(_) => {
                    tracing::debug!(
                        target: "riode::toolkit",
                        key = ?self.key,
                        "this query opted into persistence but the persister's pattern excludes it"
                    );
                }
                None => tracing::warn!(
                    target: "riode::toolkit",
                    key = ?self.key,
                    "this query opted into persistence but no QueryPersister is attached; it stays in memory"
                ),
            }
        }

        match self.enabled {
            // The gate is a subscription, not a condition read once. Its own
            // reads are what wake the fetch, so a gate that flips true because an
            // input appeared arms with no rebuild — the failure that made a
            // gated query sit stale forever, unnoticed because nothing in the
            // tree used it.
            //
            // The arming is deferred to the pump on purpose: reading the entry's
            // signals *inside* the effect would subscribe the effect to its own
            // output, and a landed fetch would re-arm it — with the default
            // `stale_after` of zero, that is a request per frame. On the pump
            // there is no observer, so the reads are values and nothing more.
            //
            // Closing the gate does nothing, and could not: the flight belongs
            // to the entry every reader of this key shares, and a per-call-site
            // closure has no right to abort it. A later opening arms again.
            Some(gate) => {
                let armed = Rc::clone(&fire);
                let window = stale.clone();
                use_effect(move || {
                    if gate() {
                        let armed = Rc::clone(&armed);
                        let window = window.clone();
                        spawn_task(
                            || (),
                            move |()| {
                                if window.get() {
                                    (armed)();
                                }
                            },
                        );
                    }
                    Box::new(|| {}) as Teardown
                });
            }
            None => {
                if entry.is_stale(clock.now()) {
                    (fire)();
                }
            }
        }

        Query {
            data,
            carried,
            status,
            fetching,
            stale,
            error,
            updated_at,
            fire,
            flight: slot,
            owner,
        }
    }
}

/// A live read: the signals to render from, and the commands to poke it.
#[derive(Clone)]
pub struct Query<T: Clone + 'static> {
    /// The last successful value, kept across a failed refetch.
    pub data: Signal<Option<T>>,
    /// The previous key's value, when `keep_previous` is on — a *view* fallback
    /// for this call site, never written into the shared cache.
    pub carried: Option<T>,
    /// Where the read stands.
    pub status: Signal<QueryStatus>,
    /// Whether a fetch is in flight.
    pub fetching: Signal<bool>,
    /// Whether the value is older than `stale_after`, or was invalidated.
    ///
    /// Derived over `updated_at`: an invalidation flips this to `true` for
    /// every reader without a rebuild, and a landed fetch flips it back.
    pub stale: Computed<bool>,
    /// The last failure.
    pub error: Signal<Option<HookError>>,
    /// When the current value landed.
    pub updated_at: Signal<Option<Instant>>,
    fire: Rc<dyn Fn()>,
    flight: FlightSlot,
    owner: Rc<()>,
}

impl<T: Clone + 'static> Query<T> {
    /// Fetches now, ignoring `stale_after`.
    pub fn refetch(&self) {
        (self.fire)()
    }

    /// Abandons the in-flight fetch **this call site started**, leaving the value
    /// on hand.
    ///
    /// The entry's run is bumped first and `fetching` cleared immediately: a
    /// fetch body blocked in a call does not poll its token, so waiting for the
    /// apply step would leave `fetching == true` and make the next `refetch`
    /// return early as "already fetching" — a cancel that cancels the future
    /// too.
    ///
    /// A reader that joined somebody else's flight detaches instead: it does not
    /// abort the request and does not clear the spinner, because that spinner is
    /// the other reader's answer arriving. Before this, a second reader's
    /// `cancel` cleared the shared `fetching` while the request was still out
    /// and the first reader was still waiting for it.
    pub fn cancel(&self) {
        if !self.flight.borrow_mut().cancel_owned_by(&self.owner) {
            return;
        }
        self.fetching.set(false);
        self.status.set(if self.data.get().is_some() {
            QueryStatus::Success
        } else {
            QueryStatus::Idle
        });
    }

    /// A projection that only wakes its readers when `equality` says it changed.
    ///
    /// Without the policy a `String` or `Vec` projection is a fresh allocation
    /// on every refetch, so every poll looks like a change and the list flickers.
    pub fn select<U: Same + Clone + 'static>(
        &self,
        project: impl Fn(&T) -> U + 'static,
        equality: Equality,
    ) -> Signal<Option<U>> {
        let selected = use_signal(None::<U>);
        let data = self.data;
        // What was last written, kept beside the signal rather than read back
        // from it: reading `selected` inside the effect would subscribe the
        // effect to its own output, and with `Equality::Never` the write re-runs
        // the effect, which writes again — a synchronous loop until the stack
        // ends.
        let written: Rc<RefCell<Option<Option<U>>>> = use_cell(|| None);
        use_effect(move || {
            let next = data.get().map(|value| project(&value));
            let changed = match &*written.borrow() {
                Some(last) => !equality.same(last, &next),
                None => true,
            };
            if changed {
                *written.borrow_mut() = Some(next.clone());
                selected.set(next);
            }
            Box::new(|| {}) as Teardown
        });
        selected
    }
}
