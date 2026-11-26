// Responsibility: Bounded shared worker pool for off-thread user tasks.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Arc, Mutex, OnceLock};

type Job = Box<dyn FnOnce() + Send>;

struct Pool {
    sender: Mutex<mpsc::Sender<Job>>,
}

static POOL: OnceLock<Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let workers =
            std::thread::available_parallelism().map_or(2, |count| count.get().clamp(1, 4));
        for index in 0..workers {
            let receiver = Arc::clone(&receiver);
            std::thread::Builder::new()
                .name(format!("riode-task-{index}"))
                .spawn(move || loop {
                    let job = {
                        let guard = receiver.lock().expect("task pool receiver poisoned");
                        guard.recv()
                    };
                    match job {
                        Ok(job) => {
                            drop(catch_unwind(AssertUnwindSafe(job)));
                        }
                        Err(_) => break,
                    }
                })
                .expect("failed to spawn riode task worker");
        }
        Pool {
            sender: Mutex::new(sender),
        }
    })
}

pub(super) fn submit(job: Job) {
    let pool = pool();
    let sender = pool.sender.lock().expect("task pool sender poisoned");
    drop(sender.send(job));
}
