// Responsibility: use_infinite_query — cursor paging, flattened, cached like any other read.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use riode_core::reactive::computed::Computed;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{use_runtime, Cancel, HookError, HookResult, Key};

use crate::entry::DEFAULT_GC_AFTER;
use crate::query::{use_query, Query};
use crate::retry::Retry;
use crate::status::QueryStatus;

/// One page of a paged read.
///
/// `next` is a **cursor**, not a page number: a feed re-orders under you, and `page=3` is a different
/// page by the time you ask for it. A page that answers `None` ends the list — there is no "last page"
/// flag to keep in step with the data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<T> {
    /// The page's rows, in order.
    pub items: Vec<T>,
    /// Where the page after this one starts, or `None` when this is the last one.
    pub next: Option<String>,
}

impl<T> Page<T> {
    /// A page that points at a next one.
    pub fn new(items: impl Into<Vec<T>>, next: impl Into<String>) -> Self {
        Self {
            items: items.into(),
            next: Some(next.into()),
        }
    }

    /// The last page: nothing follows it.
    pub fn last(items: impl Into<Vec<T>>) -> Self {
        Self {
            items: items.into(),
            next: None,
        }
    }
}

/// A cursor-paged read.
///
/// Every list that pages hand-rolls the same three things — the accumulated rows, the cursor, and the
/// done flag — and the three drift apart: a refetch that appends the first page to the list it already
/// has, a `has_more` that stays true after the last page, a remount that starts over. This owns all
/// three, and the page list *is* the cached value, so a second call site on the same key reads what
/// the first one paid for.
pub fn use_infinite_query<K: Key + Send>(key: K) -> UseInfiniteQuery<K> {
    UseInfiniteQuery { key }
}

/// The first step of [`use_infinite_query`]; `.page(..)` supplies the work.
pub struct UseInfiniteQuery<K: Key + Send> {
    key: K,
}

impl<K: Key + Send> UseInfiniteQuery<K> {
    /// Attaches the fetch and returns the policy builder.
    ///
    /// The fetch takes the cursor it should continue from — `None` for the first page — so a call
    /// site never assembles `?after=…` itself, and never has to remember which page it is on.
    pub fn page<T, F>(self, fetch: F) -> UseInfiniteCall<K, T>
    where
        T: Clone + Send + 'static,
        F: Fn(Option<&str>, &Cancel) -> HookResult<Page<T>> + Send + Sync + 'static,
    {
        UseInfiniteCall {
            key: self.key,
            fetch: Arc::new(fetch),
            stale_after: Duration::ZERO,
            gc_after: DEFAULT_GC_AFTER,
            retry: Retry::never(),
        }
    }
}

/// The fetch a page builder holds: cursor in, one page out.
type PageFetch<T> = Arc<dyn Fn(Option<&str>, &Cancel) -> HookResult<Page<T>> + Send + Sync>;

/// What the *next* fetch should do.
///
/// The fetch runs on a backend thread and cannot read a signal, so the little it needs to know is
/// carried here: the pages to build on, the cursor to ask for, and whether to start over. Written on
/// the reactive thread — by [`InfiniteQuery::next_page`] and [`InfiniteQuery::refresh`] — read once
/// per fetch. Nothing else touches it, which is why it is a plain mutex and not a signal.
struct Plan<T> {
    pages: Vec<Page<T>>,
    cursor: Option<String>,
    restart: bool,
}

impl<T> Default for Plan<T> {
    fn default() -> Self {
        // A fresh read starts over: the automatic fetch on mount and the automatic refetch on staleness
        // both mean "the list from the top". Only a click asks for the next page.
        Self {
            pages: Vec::new(),
            cursor: None,
            restart: true,
        }
    }
}

/// The policy builder, finished by [`UseInfiniteCall::call`].
pub struct UseInfiniteCall<K: Key + Send, T: Clone + Send + 'static> {
    key: K,
    fetch: PageFetch<T>,
    stale_after: Duration,
    gc_after: Duration,
    retry: Retry,
}

impl<K: Key + Send, T: Clone + Send + 'static> UseInfiniteCall<K, T> {
    /// How long the list is served without revalidating. Default: zero, so a mount revalidates.
    pub fn stale_after(mut self, window: Duration) -> Self {
        self.stale_after = window;
        self
    }

    /// How long the list is kept after the last call site stops reading the key.
    pub fn gc_after(mut self, window: Duration) -> Self {
        self.gc_after = window;
        self
    }

    /// How a failed page is retried.
    pub fn retry(mut self, retry: Retry) -> Self {
        self.retry = retry;
        self
    }

    /// Reads the list, one page per fetch.
    pub fn call(self) -> InfiniteQuery<T> {
        let plan: Arc<Mutex<Plan<T>>> = Arc::new(Mutex::new(Plan::default()));
        let fetch = {
            let plan = Arc::clone(&plan);
            let page = Arc::clone(&self.fetch);
            move |_key: &K, cancel: &Cancel| {
                let (base, cursor, restart) = {
                    let plan = plan.lock();
                    (plan.pages.clone(), plan.cursor.clone(), plan.restart)
                };
                let fetched = page(cursor.as_deref(), cancel)?;
                // A server that answers the cursor it was given would let "load more" spin forever,
                // one identical page at a time. It is a server bug, not a caller bug, so it is said out
                // loud once and the list ends rather than looping.
                let next = if cursor.is_some() && fetched.next == cursor {
                    tracing::warn!(
                        target: "riode::toolkit",
                        cursor = cursor.as_deref().unwrap_or_default(),
                        "a page answered the cursor it was given; treating it as the end of the list"
                    );
                    None
                } else {
                    fetched.next
                };
                let mut pages = if restart { Vec::new() } else { base };
                pages.push(Page {
                    items: fetched.items,
                    next,
                });
                Ok(pages)
            }
        };

        let query = use_query(self.key)
            .fetch(fetch)
            .stale_after(self.stale_after)
            .gc_after(self.gc_after)
            .retry(self.retry)
            .call();
        let runtime = use_runtime();

        // A handle, a fake: the flattened list is a projection over the cached pages, so it is a
        // `Computed` and a component reading it wakes on a page landing and on nothing else.
        let pages = query.data;
        let flattened = {
            let pages = pages;
            Computed::new(runtime.clone(), move || {
                pages
                    .get()
                    .unwrap_or_default()
                    .into_iter()
                    .flat_map(|page| page.items)
                    .collect::<Vec<T>>()
            })
        };
        let has_more = {
            let pages = pages;
            Computed::new(runtime.clone(), move || {
                pages
                    .get()
                    .and_then(|pages| pages.last().and_then(|page| page.next.clone()))
                    .is_some()
            })
        };
        // A first page and a next page are the same fetch, so the one `fetching` flag cannot tell them
        // apart — but "is the list already up, and is another page coming" is a projection, not a
        // second flag to keep in step.
        let fetching_next = {
            let pages = pages;
            let fetching = query.fetching;
            Computed::new(runtime, move || {
                fetching.get() && pages.get().is_some_and(|pages| !pages.is_empty())
            })
        };

        let stale = query.stale.clone();
        InfiniteQuery {
            pages,
            all_items: flattened,
            has_more,
            fetching_next,
            status: query.status,
            fetching: query.fetching,
            error: query.error,
            updated_at: query.updated_at,
            stale,
            plan,
            inner: query,
        }
    }
}

/// A live paged read: the list to render, and the commands to extend it.
#[derive(Clone)]
pub struct InfiniteQuery<T: Clone + Send + 'static> {
    /// The pages in order, `None` until the first one lands. Reads the cache directly.
    pub pages: Signal<Option<Vec<Page<T>>>>,
    /// Every row of every page, flattened — the `<for>` input.
    pub all_items: Computed<Vec<T>>,
    /// Whether another page exists, from the last page's own cursor.
    pub has_more: Computed<bool>,
    /// Whether a fetch is in flight *and* the list is already up: the "loading more" spinner.
    pub fetching_next: Computed<bool>,
    /// Where the read stands.
    pub status: Signal<QueryStatus>,
    /// Whether any fetch is in flight.
    pub fetching: Signal<bool>,
    /// The last failure, cleared by the next success. A failed *next* page keeps the list on screen.
    pub error: Signal<Option<HookError>>,
    /// When the list last landed a page.
    pub updated_at: Signal<Option<Instant>>,
    /// Whether the list is older than `stale_after`, or was invalidated.
    pub stale: Computed<bool>,
    plan: Arc<Mutex<Plan<T>>>,
    inner: Query<Vec<Page<T>>>,
}

impl<T: Clone + Send + 'static> InfiniteQuery<T> {
    /// Fetches the page after the last one. Returns `false` when there is nothing to ask for — the
    /// list is already complete, or has not landed its first page yet.
    ///
    /// The cursor comes from the last page rather than from a counter, which is what keeps a list that
    /// re-ordered underneath you from skipping or repeating rows.
    pub fn next_page(&self) -> bool {
        let Some(pages) = self.pages.get() else {
            return false;
        };
        let Some(cursor) = pages.last().and_then(|page| page.next.clone()) else {
            return false;
        };
        {
            let mut plan = self.plan.lock();
            plan.pages = pages;
            plan.cursor = Some(cursor);
            plan.restart = false;
        }
        self.inner.refetch();
        true
    }

    /// Fetches the list again from the first page, replacing what is on screen when it lands.
    ///
    /// Replacing rather than appending is the whole point: a refresh that appends is the bug every
    /// hand-rolled list ships once.
    pub fn refresh(&self) {
        *self.plan.lock() = Plan::default();
        self.inner.refetch();
    }

    /// Fetches now, keeping the policy: a stale list revalidates from the top, like [`refresh`].
    ///
    /// [`refresh`]: Self::refresh
    pub fn refetch(&self) {
        self.refresh();
    }

    /// Abandons the fetch this call site started, keeping the pages on hand.
    pub fn cancel(&self) {
        self.inner.cancel();
    }
}
