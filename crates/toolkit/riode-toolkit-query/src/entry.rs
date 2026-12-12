// Responsibility: One cached read — the signals that *are* its state.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_core::reactive::signal::Signal;
use riode_core::reactive::SignalRead;
use riode_toolkit_common::{cancel, ApplyTicket, Cancel, Canceller, ClockSlot, HookError, Key, Runtime};

use crate::status::QueryStatus;

/// How many call sites are watching one entry, and when the last one let go.
///
/// The cache needs one fact it cannot derive from anything else: whether anybody is still reading
/// this entry. `Rc::strong_count` cannot answer it — the map holds a handle, `find` hands out more,
/// and a caller holding a read view is not a subscriber — so the count is explicit.
///
/// The drop that ends the count stamps the clock, which is what makes the eviction window mean
/// "unread for this long" rather than "written this long ago": a value nobody has stopped looking at
/// must not be collected out from under them however old it is.
pub(crate) struct Observers {
    count: Cell<usize>,
    idle_since: Cell<Option<Instant>>,
}

impl Observers {
    fn new(now: Instant) -> Rc<Self> {
        Rc::new(Self {
            count: Cell::new(0),
            // A cold entry nobody ever reads is collectible from the start: an entry created and
            // then abandoned (a `find` on a key that was never mounted) must not live forever.
            idle_since: Cell::new(Some(now)),
        })
    }

    /// How many call sites hold a lease.
    pub(crate) fn count(&self) -> usize {
        self.count.get()
    }

    /// Whether the cache may drop the entry it belongs to at `now`.
    ///
    /// Both halves matter: a reader protects it regardless of age, and an entry nobody has stopped
    /// watching is not evictable at any age.
    pub(crate) fn collectible(&self, now: Instant, window: Duration) -> bool {
        if self.count.get() > 0 {
            return false;
        }
        self.idle_since
            .get()
            .is_some_and(|since| now.saturating_duration_since(since) > window)
    }
}

/// A live claim on one cached entry: while any clone exists, [`QueryClient::sweep`] will not drop it.
///
/// [`QueryClient::sweep`]: crate::QueryClient::sweep
///
/// `Clone` is the same claim, not a second one — the count is per lease, so a head and the hook slot
/// that owns it share one, and the entry becomes evictable when the holding *scope* ends rather than
/// when one build's value goes out of fashion.
#[derive(Clone)]
pub struct Observer {
    observers: Rc<Observers>,
    clock: ClockSlot,
}

impl Drop for Observer {
    fn drop(&mut self) {
        let count = self.observers.count.get();
        debug_assert!(count > 0, "an observer lease dropped more often than it was taken");
        let remaining = count.saturating_sub(1);
        self.observers.count.set(remaining);
        if remaining == 0 {
            self.observers
                .idle_since
                .set(Some(self.clock.now()));
        }
    }
}

/// One cached read.
///
/// The entry holds signals rather than a value plus watchers, because a signal
/// is already runtime-scoped and shared: two call sites with the same key read
/// the same signals, and a component that unmounts cannot take the cache with
/// it. Everything below the hook is therefore a normal `Signal` write.
///
/// **Its state is the cache's, so the writes are the cache's.** `status`,
/// `fetching` and `updated_at` are a bookkeeping contract — a value written into
/// `data` without stamping `updated_at` never goes stale, and `fetching` flipped
/// by hand turns the spinner into a lie nobody clears. `QueryClient::set_data`
/// is the sanctioned write (it stamps, promotes the status and clears the error).
///
/// The type is crate-only: what a caller gets from `QueryClient::find` is an
/// [`EntryRead`], which hands out a read handle and nothing writable. An app's
/// own handle is the hook head (`UseQueryCall`), which carries its own signals —
/// the toolkit's idiom.
pub(crate) struct Entry<K: Key + Send, T: Clone + 'static> {
    /// The key this entry answers for.
    pub(crate) key: K,
    /// The last successful value, kept across a failed refetch.
    pub(crate) data: Signal<Option<T>>,
    /// Where the read stands.
    pub(crate) status: Signal<QueryStatus>,
    /// Whether a fetch is in flight.
    pub(crate) fetching: Signal<bool>,
    /// The last failure, cleared by the next success.
    pub(crate) error: Signal<Option<HookError>>,
    /// When the current value landed. `None` means "must fetch".
    pub(crate) updated_at: Signal<Option<Instant>>,
    /// How long a value stays fresh.
    pub(crate) stale_after: Duration,
    /// How long an entry nothing observes is kept before the cache may drop it.
    ///
    /// A `Cell`, because two call sites can ask for different windows and the first mount's answer
    /// is the one the entry lives by — the same rule as `stale_after`, and reported the same way.
    pub(crate) gc_after: Cell<Duration>,
    /// Who is watching, so eviction can tell "nobody reads this" from "the map happens to hold it".
    pub(crate) observers: Rc<Observers>,
    /// The clock the observer count stamps with, shared with whoever takes a lease.
    pub(crate) clock: ClockSlot,
    /// The one flight this entry allows. Shared with every call site's handle, so
    /// ownership of the request is a fact about the entry rather than a tally each
    /// call site keeps beside it.
    pub(crate) flight: FlightSlot,
}

/// How long an unread entry is kept, unless a call site says otherwise.
///
/// Five minutes: long enough that a tab switched away from and back is warm, short enough that a
/// bar left open for a day is not a leak. A value is not a contract — `use_query(..).gc_after(..)`
/// states it per key.
pub(crate) const DEFAULT_GC_AFTER: Duration = Duration::from_secs(300);

/// The entry's single flight, shared with the call sites that read it.
pub(crate) type FlightSlot = Rc<RefCell<FlightState>>;

/// Who asked for the fetch in flight, and how to end it.
///
/// One flight per key is the cache's contract, and the contract only holds if
/// there is one place that says who owns it: the canceller, the run the entry is
/// on, and the call site that started it. Kept inside the entry so no call site
/// can hold a stale copy.
///
/// The run is a [`ApplyTicket`], not a number: a generation counter had to be
/// bumped by every writer, and the apply step had to remember to compare it. The
/// ticket is voided by whoever supersedes the run, so `settle` asks the question
/// the callback actually has — *am I still the live one* — and cannot be fooled by
/// a counter that was not bumped.
#[derive(Default)]
pub(crate) struct FlightState {
    /// The live run, held so its owner can retire it.
    ticket: Option<ApplyTicket>,
    /// The token of the run in flight, held so its owner can cancel it.
    canceller: Option<Canceller>,
    /// The call site that started the run. Identity is the handle, not a name.
    owner: Option<Rc<()>>,
}

impl FlightState {
    /// Starts a run for `owner`, superseding whatever was in flight.
    pub(crate) fn start(&mut self, owner: Rc<()>) -> (ApplyTicket, Cancel) {
        if let Some(superseded) = self.ticket.take() {
            superseded.void();
        }
        let ticket = ApplyTicket::new();
        let (token, canceller) = cancel::channel();
        self.ticket = Some(ticket.clone());
        self.canceller = Some(canceller);
        self.owner = Some(owner);
        (ticket, token)
    }

    /// Ends the flight, but only the one `owner` started. Reports whether it did.
    ///
    /// A reader that joined someone else's fetch may stop watching; it may not
    /// abort the request, and it may not clear the spinner — that spinner is the
    /// other reader's answer arriving.
    pub(crate) fn cancel_owned_by(&mut self, owner: &Rc<()>) -> bool {
        let ours = match &self.owner {
            Some(current) => Rc::ptr_eq(current, owner),
            None => false,
        };
        if !ours {
            return false;
        }
        if let Some(retired) = self.ticket.take() {
            retired.void();
        }
        self.owner = None;
        match self.canceller.take() {
            Some(canceller) => {
                canceller.cancel();
                true
            }
            None => false,
        }
    }

    /// Settles the run holding `ticket`, if it is still the live one. Reports whether it was.
    ///
    /// Settling spends the ticket, so the same run cannot publish twice.
    pub(crate) fn settle(&mut self, ticket: &ApplyTicket) -> bool {
        if !ticket.is_live() {
            return false;
        }
        ticket.void();
        self.ticket = None;
        self.canceller = None;
        self.owner = None;
        true
    }
}

impl<K: Key + Send, T: Clone + 'static> Entry<K, T> {
    /// Creates the entry's signals on `runtime`.
    ///
    /// A second call site asking for a different `stale_after` cannot change
    /// this: the first mount wins, and the hook reports the disagreement.
    pub(crate) fn new(
        runtime: &Runtime,
        clock: ClockSlot,
        key: K,
        stale_after: Duration,
        gc_after: Duration,
    ) -> Self {
        let observers = Observers::new(clock.now());
        Self {
            key,
            gc_after: Cell::new(gc_after),
            observers,
            clock,
            data: Signal::new(Rc::clone(runtime), None),
            status: Signal::new(Rc::clone(runtime), QueryStatus::Idle),
            fetching: Signal::new(Rc::clone(runtime), false),
            error: Signal::new(Rc::clone(runtime), None),
            updated_at: Signal::new(Rc::clone(runtime), None),
            stale_after,
            flight: Rc::new(RefCell::new(FlightState::default())),
        }
    }

    /// Publishes a value that came from somewhere other than a fetch — a restored cache entry.
    ///
    /// `at` is when the value was *actually* obtained. For a restored entry that is not now: keeping the
    /// original age is what lets `stale_after` decide to refresh behind it, instead of trusting a
    /// week-old value forever because it happened to be read from disk this morning.
    pub(crate) fn seed(&self, value: T, at: Option<Instant>) {
        self.data.set(Some(value));
        self.status.set(QueryStatus::Success);
        self.error.set(None);
        self.updated_at.set(at);
    }

    /// Takes a claim on this entry, releasing it when the last clone drops.
    pub(crate) fn observe(&self) -> Observer {
        self.observers.count.set(self.observers.count.get() + 1);
        // A watched entry is not idle, however long ago it was last read.
        self.observers.idle_since.set(None);
        Observer {
            observers: Rc::clone(&self.observers),
            clock: self.clock.clone(),
        }
    }

    /// Whether the cache may drop this entry at `now`.
    pub(crate) fn collectible(&self, now: Instant) -> bool {
        self.observers.collectible(now, self.gc_after.get())
    }

    /// The entry's flight, for a call site's handle.
    pub(crate) fn flight(&self) -> FlightSlot {
        Rc::clone(&self.flight)
    }

    /// Whether the value on hand is too old to trust.
    pub(crate) fn is_stale(&self, now: Instant) -> bool {
        match self.updated_at.get() {
            None => true,
            Some(at) => now.saturating_duration_since(at) > self.stale_after,
        }
    }
}

/// What a caller is handed for one cached entry: a read view, never the entry.
///
/// The fields are `pub(crate)` and the signals are not reachable through this
/// type — every accessor returns [`SignalRead`], which is `get` and nothing
/// else. That is what makes the write the cache's: `Signal::set` is public, so
/// handing out a `Signal` would leave
/// `client.find(&k).unwrap().fetching().set(true)` spellable from outside, and a
/// spinner set by hand is a spinner nobody clears. With the view, the only way a
/// value enters the cache is [`QueryClient::set_data`], which stamps
/// `updated_at`, promotes the status and clears the error in one place.
///
/// ```compile_fail
/// use riode_core::reactive::SignalRead;
/// use riode_toolkit_query::use_query_client;
///
/// let client = use_query_client();
/// if let Some(entry) = client.find::<u32, String>(&7) {
///     let _spinner = entry.fetching().get(); // reading is the whole surface
///     entry.fetching().set(true);            // and there is no `set`
/// }
/// ```
///
/// [`QueryClient::set_data`]: crate::QueryClient::set_data
#[derive(Clone)]
pub struct EntryRead<K: Key + Send, T: Clone + 'static> {
    /// The entry this view reads. Owned rather than borrowed: the cache's map
    /// borrow is released before a caller sees the view, so an accessor is never
    /// holding a `RefCell` borrow of the cache.
    entry: Rc<Entry<K, T>>,
}

impl<K: Key + Send, T: Clone + 'static> EntryRead<K, T> {
    /// A view of `entry`.
    pub(crate) fn new(entry: Rc<Entry<K, T>>) -> Self {
        Self { entry }
    }

    /// The key this entry answers for.
    pub fn key(&self) -> &K {
        &self.entry.key
    }

    /// The last successful value, subscribing the reader.
    pub fn data(&self) -> impl SignalRead<Option<T>> + Copy + 'static {
        self.entry.data
    }

    /// Where the read stands.
    pub fn status(&self) -> impl SignalRead<QueryStatus> + Copy + 'static {
        self.entry.status
    }

    /// Whether a fetch is in flight.
    pub fn fetching(&self) -> impl SignalRead<bool> + Copy + 'static {
        self.entry.fetching
    }

    /// The last failure, cleared by the next success.
    pub fn error(&self) -> impl SignalRead<Option<HookError>> + Copy + 'static {
        self.entry.error
    }

    /// When the current value landed; `None` means "must fetch".
    pub fn updated_at(&self) -> impl SignalRead<Option<Instant>> + Copy + 'static {
        self.entry.updated_at
    }

    /// How long a value stays fresh.
    pub fn stale_after(&self) -> Duration {
        self.entry.stale_after
    }

    /// Whether the value on hand is too old to trust.
    pub fn is_stale(&self, now: Instant) -> bool {
        self.entry.is_stale(now)
    }
}

#[cfg(test)]
#[path = "flight_state_tests.rs"]
mod flight_state_tests;
