// Responsibility: The thread that compiles material pipelines off the frame, and the bookkeeping
// that stops one signature being compiled twice.

use rustc_hash::FxHashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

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
        lane: riode_render_contract::Lane,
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

/// The compile thread and the two ends of its channel.
///
/// One thread, not a pool: a frame misses at most a handful of signatures, they are independent of
/// each other only in principle (they all end in the same driver lock), and a second thread would add
/// an ordering problem to a cache that currently has none.
pub(super) struct Prewarm {
    /// `None` once the thread is gone, or if it never started: a request then reports `false`, and
    /// the cache compiles inline.
    jobs: Option<Sender<Request>>,
    done: Receiver<Compiled>,
    /// Requests handed to the thread and not yet collected. A frame that needs one of these must not
    /// enqueue it again — it must wait for the answer it already asked for.
    in_flight: FxHashSet<PipelineKey>,
    /// Kept so the thread can be waited for rather than detached: it holds a device handle, and a
    /// process that destroys the device under a running compile is a crash, not a shutdown race.
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Prewarm {
    fn drop(&mut self) {
        // Closing the channel ends the thread's loop; joining makes the device's teardown ordered
        // after it. A compile in flight delays the drop by its own duration, which is the price of
        // not detaching.
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            // Its own outcome is not ours to report: it ended because the channel closed.
            worker.join().ok();
        }
    }
}

impl Prewarm {
    /// Starts the thread for one device.
    ///
    /// A thread that cannot be started is not an error: the sender's channel closes, `request`
    /// reports `false`, and the cache compiles inline as it always did.
    pub(super) fn new(device: Arc<wgpu::Device>, cache: Option<wgpu::PipelineCache>) -> Self {
        let (jobs, job_rx) = channel::<Request>();
        let (result_tx, done) = channel::<Compiled>();
        let worker = std::thread::Builder::new()
            .name("riode-material-compile".to_owned())
            .spawn(move || worker(&job_rx, &result_tx, &device, cache.as_ref()))
            .ok();
        Self {
            jobs: worker.as_ref().map(|_| jobs),
            done,
            in_flight: FxHashSet::default(),
            worker,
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
    jobs: &Receiver<Request>,
    done: &Sender<Compiled>,
    device: &wgpu::Device,
    cache: Option<&wgpu::PipelineCache>,
) {
    while let Ok(request) = jobs.recv() {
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
        if done.send(compiled).is_err() {
            // The cache is gone; nothing left to compile for.
            break;
        }
    }
}
