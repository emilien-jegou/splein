// Responsibility: use_queries — several reads under one handle, and the three facts their union has.

use std::rc::Rc;

use riode_core::reactive::computed::Computed;
use riode_toolkit_common::{use_runtime, HookError, Key};

use crate::query::{Query, UseQueryCall};

/// One read, as its siblings need to see it.
///
/// The children are heterogeneous — different keys, different value types — so the aggregate is built
/// from a list of these rather than from a type that names every child. Each method reads the signal it
/// reports on, which is what subscribes the projection to that child.
trait ChildRead {
    /// Whether this child has a value on hand.
    fn ready(&self) -> bool;
    /// This child's last failure, if it has one.
    fn error(&self) -> Option<HookError>;
    /// Whether this child has a fetch in flight.
    fn fetching(&self) -> bool;
}

impl<T: Clone + Send + 'static> ChildRead for Query<T> {
    fn ready(&self) -> bool {
        self.data.get().is_some()
    }

    fn error(&self) -> Option<HookError> {
        self.error.get()
    }

    fn fetching(&self) -> bool {
        self.fetching.get()
    }
}

/// A group of reads, and the facts that are only true of all of them together.
///
/// Not a combinator algebra: the tuple *is* the API, and these are projections over it. Nothing here
/// fetches, retries or orders anything — each child keeps its own key, policy and flight, which is what
/// makes three unrelated panes composable without a scheduler deciding their order.
pub struct Queries<Q> {
    /// The reads themselves, so a pane can render each one's own `data`, `status` and `error`.
    pub children: Q,
    /// Whether every child has a value: the pane is safe to lay out.
    pub all_ready: Computed<bool>,
    /// The first failure among the children, in tuple order, or `None` when all are clean.
    ///
    /// One failing key does not clear the others' data — a dashboard with a dead weather API is still a
    /// dashboard — so an error here is a banner, not a blank page.
    pub any_error: Computed<Option<HookError>>,
    /// Whether any child has a fetch in flight.
    pub fetching: Computed<bool>,
}

impl<Q: Clone> Clone for Queries<Q> {
    fn clone(&self) -> Self {
        Self {
            children: self.children.clone(),
            all_ready: self.all_ready.clone(),
            any_error: self.any_error.clone(),
            fetching: self.fetching.clone(),
        }
    }
}

/// What a tuple of unfinished reads aggregates into.
///
/// Implemented for tuples of one to four, because a pane with five independent reads is a pane with a
/// design problem. A trait rather than a set of overloads because Rust has no function overloading, and
/// one name for the hook is worth the ceremony.
pub trait QueryGroup: Sized {
    /// The handle the group becomes.
    type Aggregate;

    /// Finishes every child and builds the projections over them.
    fn aggregate(self) -> Self::Aggregate;
}

/// Several reads at once, under one handle.
///
/// ```rust,no_run
/// # use riode_toolkit_query::{use_queries, use_query};
/// # fn panel() {
/// let dash = use_queries((
///     use_query("battery").fetch(|_k, _c| Ok(91u32)),
///     use_query("weather").fetch(|_k, _c| Ok("rain".to_string())),
/// ));
/// dash.all_ready.get();            // every child has a value
/// dash.any_error.get();            // the first failure, if any
/// dash.children.0.data.get();      // and each child is still itself
/// # }
/// ```
pub fn use_queries<G: QueryGroup>(children: G) -> G::Aggregate {
    children.aggregate()
}

/// Builds the three projections over one child list, shared by all of them.
fn project(
    reads: Vec<Rc<dyn ChildRead>>,
) -> (
    Computed<bool>,
    Computed<Option<HookError>>,
    Computed<bool>,
) {
    let runtime = use_runtime();
    let reads = Rc::new(reads);

    let all_ready = {
        let reads = Rc::clone(&reads);
        Computed::new(Rc::clone(&runtime), move || {
            reads.iter().all(|child| child.ready())
        })
    };
    let any_error = {
        let reads = Rc::clone(&reads);
        Computed::new(Rc::clone(&runtime), move || {
            reads.iter().find_map(|child| child.error())
        })
    };
    let fetching = Computed::new(runtime, move || {
        reads.iter().any(|child| child.fetching())
    });
    (all_ready, any_error, fetching)
}

/// One `QueryGroup` impl per arity: a tuple has no common supertype to iterate, so the elements have to
/// be named, and naming them is the only thing this macro does.
macro_rules! query_group {
    ($($index:tt: $key:ident($value:ident) as $finished:ident),+) => {
        impl<$($key: Key + Send, $value: Clone + Send + 'static),+> QueryGroup
            for ($(UseQueryCall<$key, $value>,)+)
        {
            type Aggregate = Queries<($(Query<$value>,)+)>;

            fn aggregate(self) -> Self::Aggregate {
                let ($($finished,)+) = self;
                let children = ($($finished.call(),)+);
                let reads: Vec<Rc<dyn ChildRead>> = vec![
                    $( Rc::new(children.$index.clone()) as Rc<dyn ChildRead>, )+
                ];
                let (all_ready, any_error, fetching) = project(reads);
                Queries {
                    children,
                    all_ready,
                    any_error,
                    fetching,
                }
            }
        }
    };
}

query_group!(0: K0(T0) as first);
query_group!(0: K0(T0) as first, 1: K1(T1) as second);
query_group!(0: K0(T0) as first, 1: K1(T1) as second, 2: K2(T2) as third);
query_group!(
    0: K0(T0) as first,
    1: K1(T1) as second,
    2: K2(T2) as third,
    3: K3(T3) as fourth
);
