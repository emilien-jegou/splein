// Responsibility: The thread that compiles material pipelines off the frame, and the bookkeeping
// that stops one signature being compiled twice.

use rustc_hash::FxHashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use super::compiled::{Compiled, PipelineKey};
use super::create::{compile_effect, compile_material};

/// One compile request.
///
/// It owns what it needs — the composed WGSL, the sizes, the flags — so that no borrow of the scene,
/// the cache or the renderer survives the hand-off. That is the whole point of the indirection: the
/// frame that discovered the miss returns to its caller, and the work outlives it.
pub(super) enum Request {
    Material {
        key: PipelineKey,
        wgsl: String,
        uniform_size: usize,
        target_format: wgpu::TextureFormat,
        needs_capture: bool,
        needs_accumulated: bool,
        /// How many elements the module's draw stamps: it decides the layouts the pipeline is
        /// built against, so the compile thread needs it as much as the draw thread does.
        lane: crate::compose::Lane,
    },
    Effect {
        key: PipelineKey,
        wgsl: String,
        uniform_size: usize,
        target_format: wgpu::TextureFormat,
        needs_accumulated: bool,
        /// The effect's blend arm: only a chain's last group lands on the target.
        replace: bool,
    },
}

impl Request {
    fn key(&self) -> PipelineKey {
        match self {
            Self::Material { key, .. } | Self::Effect { key, .. } => *key,
        }
    }
}

/// The compile threads and the two ends of their channel.
///
/// A pool, and the number of threads is a dial: one pipeline of a page that has just mounted
/// something costs 10-50 ms on its own, six of them in a row is what a click measured at 165 ms,
/// and the driver's compile is the bulk of each. They are independent — one signature is one
/// module, and the results are keyed, so no thread can file a pipeline under another's name — and
/// the ordering argument that kept this at one thread was about the *cache*, not the compiles.
/// `RIODE_COMPILE_THREADS` is the dial so that the claim is measured rather than asserted.
pub(super) struct Prewarm {
    /// `None` once the thread is gone, or if it never started: a request then reports `false`, and
    /// the cache compiles inline.
    jobs: Option<Sender<Request>>,
    done: Receiver<Compiled>,
    /// Requests handed to the thread and not yet collected. A frame that needs one of these must not
    /// enqueue it again — it must wait for the answer it already asked for.
    in_flight: FxHashSet<PipelineKey>,
    /// Kept so the threads can be waited for rather than detached: they hold device handles, and a
    /// process that destroys the device under a running compile is a crash, not a shutdown race.
    worker: Vec<std::thread::JoinHandle<()>>,
}

impl Drop for Prewarm {
    fn drop(&mut self) {
        // Closing the channel ends the thread's loop; joining makes the device's teardown ordered
        // after it. A compile in flight delays the drop by its own duration, which is the price of
        // not detaching.
        self.jobs = None;
        for worker in std::mem::take(&mut self.worker) {
            // Its own outcome is not ours to report: it ended because the channel closed.
            worker.join().ok();
        }
    }
}

impl Prewarm {
    /// Starts `threads` workers for one device.
    ///
    /// A thread that cannot be started is not an error: the sender's channel closes, `request`
    /// reports `false`, and the cache compiles inline as it always did. One worker is the floor,
    /// because a pool of zero would be that same inline path with a channel in front of it.
    pub(super) fn new(
        device: Arc<wgpu::Device>,
        cache: Option<wgpu::PipelineCache>,
        threads: usize,
    ) -> Self {
        let threads = threads.max(1);
        let (jobs, job_rx) = channel::<Request>();
        let (result_tx, done) = channel::<Compiled>();
        // One queue, many takers: `Receiver` is not shareable, so it travels behind a lock that is
        // held only around `recv`. The compile itself happens unlocked, which is the whole point of
        // more than one thread.
        let queue = Arc::new(Mutex::new(job_rx));
        let cache = Arc::new(cache);
        let mut workers = Vec::with_capacity(threads);
        for index in 0..threads {
            let queue = Arc::clone(&queue);
            let done = result_tx.clone();
            let device = Arc::clone(&device);
            let cache = Arc::clone(&cache);
            let spawned = std::thread::Builder::new()
                .name(format!("riode-material-compile-{index}"))
                .spawn(move || worker(&queue, &done, &device, cache.as_ref().as_ref()))
                .ok();
            match spawned {
                Some(worker) => workers.push(worker),
                // The rest of the pool still compiles, so a failed spawn costs parallelism, not
                // the ability to draw.
                None => break,
            }
        }
        Self {
            jobs: (!workers.is_empty()).then_some(jobs),
            done,
            in_flight: FxHashSet::default(),
            worker: workers,
        }
    }

    /// Hands one request to the thread; `false` means the thread is gone.
    pub(super) fn request(&mut self, request: Request) -> bool {
        let key = request.key();
        let Some(jobs) = self.jobs.as_ref() else {
            return false;
        };
        if jobs.send(request).is_err() {
            return false;
        }
        self.in_flight.insert(key);
        true
    }

    /// Whether this pipeline is being compiled right now.
    pub(super) fn is_compiling(&self, key: PipelineKey) -> bool {
        self.in_flight.contains(&key)
    }

    /// How many compiles the thread still owes: what a deferred frame is waiting for.
    pub(super) fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Every pipeline that landed since the last call.
    pub(super) fn take_ready(&mut self) -> Vec<Compiled> {
        let mut ready = Vec::new();
        // Empty and disconnected are the same answer here: nothing more landed.
        while let Ok(compiled) = self.done.try_recv() {
            self.in_flight.remove(&compiled.key());
            ready.push(compiled);
        }
        ready
    }
}

fn worker(
    jobs: &Mutex<Receiver<Request>>,
    done: &Sender<Compiled>,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
) {
    loop {
        // The lock covers the wait for the next job and nothing else: a thread that is compiling
        // must not keep its peers from taking one.
        let next = match jobs.lock() {
            Ok(jobs) => jobs.recv(),
            // A poisoned lock means a peer panicked mid-compile; this worker has nothing left to
            // take from a queue nobody else can reach either.
            Err(_) => break,
        };
        let Ok(request) = next else {
            break;
        };
        // What one pipeline costs on the thread that builds it. The frame only learns that it is
        // missing a pipeline; this is the number that says how long it will be missing.
        let key = request.key();
        let started = std::time::Instant::now();
        let compiled = match request {
            Request::Material {
                key,
                wgsl,
                uniform_size,
                target_format,
                needs_capture,
                needs_accumulated,
                lane,
            } => Compiled::Material(
                key,
                compile_material(
                    device,
                    &wgsl,
                    uniform_size,
                    target_format,
                    needs_capture,
                    needs_accumulated,
                    lane,
                    key.replace,
                    cache,
                ),
            ),
            Request::Effect {
                key,
                wgsl,
                uniform_size,
                target_format,
                needs_accumulated,
                replace,
            } => Compiled::Effect(
                key,
                compile_effect(
                    device,
                    &wgsl,
                    uniform_size,
                    target_format,
                    needs_accumulated,
                    replace,
                    cache,
                ),
            ),
        };
        // The thread has no frame guard of its own, so this line is `frame=unscoped`: what it
        // carries is the compile's own duration, and the frame that asked for it is the frame the
        // dispatch line before it named.
        riode_core::runtime::frame_trace::event(
            "prewarm.compiled",
            format_args!("key={:?} ns={}", key, started.elapsed().as_nanos()),
        );
        if done.send(compiled).is_err() {
            // The cache is gone; nothing left to compile for.
            break;
        }
    }
}
