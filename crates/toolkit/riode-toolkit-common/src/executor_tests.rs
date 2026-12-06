// Responsibility: The executor's gates — a bounded queue that refuses, and a worker that survives.

use std::sync::mpsc;
use std::thread;

use super::*;

#[test]
fn a_zero_queue_capacity_builds_one_real_slot() {
    // `sync_channel(0)` is a rendezvous channel: no slot at all. A `Full` that
    // reported any other number would be describing a queue nobody built.
    let executor = Executor::new(1, 0);
    assert_eq!(executor.capacity(), 1);
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    let (started_tx, started_rx) = mpsc::channel::<()>();
    executor
        .submit(move || {
            started_tx.send(()).expect("started channel open");
            let _ = gate_rx.recv();
        })
        .expect("the worker takes the first job");
    started_rx.recv().expect("the worker is gated");
    executor.submit(|| {}).expect("the one real slot takes a job");
    let error = executor.submit(|| {}).expect_err("and then it is full");
    assert_eq!(error, ExecutorError::Full { capacity: 1 });
    gate_tx.send(()).expect("opening the gate drains the queue");
    while executor.pending() != 0 {
        thread::yield_now();
    }
}

#[test]
fn pending_counts_a_queued_job_while_the_worker_is_gated() {
    let executor = Executor::new(1, 1);
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    // The gated job signals it started and then blocks on the gate, so the next
    // submit is deterministically queued behind it (no racing on timing).
    executor
        .submit(move || {
            started_tx.send(()).expect("started channel open");
            let _ = gate_rx.recv();
        })
        .expect("fits the queue");
    started_rx.recv().expect("the worker popped and is gated");
    executor
        .submit(move || done_tx.send(()).expect("done channel open"))
        .expect("queued while the worker is gated");
    assert_eq!(executor.pending(), 2, "running + queued, none finished yet");
    gate_tx.send(()).expect("opening the gate starts the drain");
    while executor.pending() != 0 {
        thread::yield_now();
    }
    done_rx.recv().expect("the queued job ran to completion");
}

#[test]
fn a_panicking_job_does_not_shrink_the_executor_or_leak_pending() {
    let executor = Executor::new(2, 4);
    executor.submit(|| panic!("boom")).expect("the panic is contained");
    let (done_tx, done_rx) = mpsc::channel::<()>();
    executor
        .submit(move || done_tx.send(()).expect("done channel open"))
        .expect("the executor still accepts work after a panic");
    done_rx.recv().expect("a worker survived and ran the next job");
    while executor.pending() != 0 {
        thread::yield_now();
    }
    assert_eq!(executor.pending(), 0, "the panicked job was accounted for");
}

#[test]
fn a_closed_executor_refuses_work_and_counts_nothing() {
    let executor = Executor::new(1, 2);
    executor.close();
    let error = executor.submit(|| {}).expect_err("a closed executor refuses work");
    assert_eq!(error, ExecutorError::Closed);
    assert_eq!(executor.pending(), 0, "refused work was never counted");
}

#[test]
fn a_slot_cloned_before_an_install_reads_the_new_executor() {
    // The slot is installed *through*, never replaced: a head that already
    // cloned it must reach the executor the test installed afterwards.
    let slot = ExecutorSlot::new(Executor::new(1, 1));
    let earlier = slot.clone();
    assert_eq!(earlier.handle().capacity(), 1);
    slot.install(Executor::new(1, 4));
    assert_eq!(
        earlier.handle().capacity(),
        4,
        "the clone reads through the slot, not a snapshot of it"
    );
}
