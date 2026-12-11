// Responsibility: The run-time host — one extension that samples the tree, one backend thread that serves it over AT-SPI.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::{Condvar, Mutex};

use super::extension::AccessibilityExtension;
use super::socket::AtspiSocket;
use super::tree::AccessibilityTree;

/// The handoff between the frame and the bus thread: one slot, overwritten.
///
/// A queue here would be wrong in both directions. The frame must not wait — registering a D-Bus
/// name blocks, and so does a client mid-call — and a client can only ever read the newest tree: an
/// older generation is not "one snapshot behind", it is a claim about a tree that no longer exists,
/// and a client diffing two of them would announce a control that was removed in between.
///
/// So the writer overwrites and the reader takes. A burst of frames that changed the tree costs one
/// publish, which is the same economics as the sampler's own rule (notify only when the tree
/// differs), carried across the thread boundary.
pub struct Inbox {
    slot: Mutex<Option<AccessibilityTree>>,
    arrival: Condvar,
    closed: AtomicBool,
}

impl Inbox {
    /// An empty, open inbox.
    pub fn new() -> Self {
        Self {
            slot: Mutex::new(None),
            arrival: Condvar::new(),
            closed: AtomicBool::new(false),
        }
    }

    /// Offers the newest snapshot. Dropped, rather than blocking, once the inbox is closed: a frame
    /// that ran after the app began tearing down has nothing to publish to.
    pub fn publish(&self, tree: AccessibilityTree) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        *self.slot.lock() = Some(tree);
        self.arrival.notify_one();
    }

    /// Waits for the next snapshot, or returns `None` once the inbox is closed and drained.
    ///
    /// Taking *is* the overwrite: two publishes and one take yield the second tree only, and the
    /// first is never served. That is the point — the caller is a bus thread that can only speak
    /// about the present.
    pub fn take(&self) -> Option<AccessibilityTree> {
        let mut slot = self.slot.lock();
        loop {
            if let Some(tree) = slot.take() {
                return Some(tree);
            }
            if self.closed.load(Ordering::Acquire) {
                return None;
            }
            self.arrival.wait(&mut slot);
        }
    }

    /// Ends the loop: the worker finishes its current publish and returns, and the socket is dropped
    /// with it — which is how the application leaves the accessibility bus.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.arrival.notify_all();
    }
}

impl Default for Inbox {
    fn default() -> Self {
        Self::new()
    }
}

/// The bus thread: register on the first tree, then serve every later one until the inbox closes.
///
/// Registration happens here and not on the frame thread because it is a blocking handshake with
/// the session bus. A desktop without an accessibility bus degrades to a loop that drains and
/// discards: the app keeps running and publishes nothing, which is what "no bus" means.
fn serve(inbox: &Inbox) {
    let Some(first) = inbox.take() else {
        return;
    };
    let Some(socket) = AtspiSocket::register(&first) else {
        return;
    };
    drain(|tree| socket.publish(tree), inbox);
}

/// Drains the inbox into `sink`, one tree at a time, until it closes.
///
/// The sink is a parameter so the loop can be proven without a bus: the rule under test is the
/// ordering and the latest-wins collapse, neither of which a D-Bus client would make easier to see.
fn drain(mut sink: impl FnMut(&AccessibilityTree), inbox: &Inbox) {
    while let Some(tree) = inbox.take() {
        sink(&tree);
    }
}

/// The run-time host: install it once and the tree an application declares is served to AT-SPI
/// clients, from a backend thread, for as long as the application runs.
///
/// ```ignore
/// App::config()
///     .extension(riode::a11y::atspi_host())
///     .run(MyApp);
/// ```
///
/// Dropping it closes the inbox, joins the thread and lets the socket fall — the application
/// disappears from the bus at teardown instead of lingering as a registered name with no server.
pub struct AtspiHost {
    inbox: Arc<Inbox>,
    worker: Option<JoinHandle<()>>,
}

impl AtspiHost {
    /// Spawns the bus thread. It blocks on nothing but the first snapshot, so this returns
    /// immediately even when the accessibility bus is slow to appear.
    pub fn spawn() -> Self {
        let inbox = Arc::new(Inbox::new());
        let worker = Arc::clone(&inbox);
        let handle = std::thread::Builder::new()
            .name("riode-a11y".into())
            .spawn(move || serve(&worker))
            .ok();
        Self {
            inbox,
            worker: handle,
        }
    }

    /// Offers a snapshot to the bus thread. Never blocks; the newest tree wins.
    pub fn publish(&self, tree: &AccessibilityTree) {
        self.inbox.publish(tree.clone());
    }
}

impl Drop for AtspiHost {
    fn drop(&mut self) {
        self.inbox.close();
        if let Some(worker) = self.worker.take() {
            // The worker is either waiting on the inbox or finishing one publish, so this join is
            // bounded by one D-Bus call. Deterministic disposal is worth it: a detached thread
            // would keep a registered name alive past the window that owned it.
            // A panic in the worker is reported rather than propagated: teardown is not the place to
            // unwind through, and the socket is dropped either way.
            if worker.join().is_err() {
                tracing::error!("the accessibility worker panicked; teardown continued");
            }
        }
    }
}

/// The one line an application writes: an [`AccessibilityExtension`] whose changes are served over
/// AT-SPI by an [`AtspiHost`].
///
/// The rare case where a feature exists and nothing depends on it is exactly what this closes: the
/// extension samples, the host publishes, and the socket — which was written, tested and wired to
/// nothing — becomes the thing a client attaches to.
pub fn atspi_host() -> AccessibilityExtension {
    let host = AtspiHost::spawn();
    AccessibilityExtension::new().on_change(move |change| host.publish(change.tree))
}

#[cfg(all(test, feature = "a11y"))]
#[path = "host_tests.rs"]
mod tests;
