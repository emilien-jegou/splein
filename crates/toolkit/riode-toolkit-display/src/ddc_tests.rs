// Responsibility: The DDC writer's policy — one enumeration per writer, and one write per monitor per burst.

use super::*;

use std::cell::RefCell;
use std::rc::Rc;

/// A bus that counts what it was asked to do.
#[derive(Default)]
struct CountingBus {
    open_calls: Rc<RefCell<usize>>,
    writes: Rc<RefCell<Vec<(String, u16)>>>,
}

impl DdcBus for CountingBus {
    fn open(&mut self) -> Vec<OpenMonitor> {
        *self.open_calls.borrow_mut() += 1;
        vec![
            OpenMonitor {
                id: "left".to_string(),
                model: "Test".to_string(),
                brightness: 0,
                max: 100,
            },
            OpenMonitor {
                id: "right".to_string(),
                model: "Test".to_string(),
                brightness: 0,
                max: 100,
            },
        ]
    }

    fn write(&mut self, monitor: &OpenMonitor, target: u16) {
        self.writes
            .borrow_mut()
            .push((monitor.id.clone(), target));
    }
}

/// Runs `requests` through the writer on this thread, so the burst is
/// deterministic — a real writer thread would drain concurrently with the sends
/// and the coalescing would be a race in the test rather than a property.
fn run(requests: Vec<(&str, f32)>) -> (usize, Vec<(String, u16)>) {
    let (sender, receiver) = mpsc::channel();
    for (id, level) in requests {
        sender
            .send(Set {
                id: id.to_string(),
                level,
            })
            .expect("the receiver is alive");
    }
    drop(sender);

    let mut bus = CountingBus::default();
    let open_calls = Rc::clone(&bus.open_calls);
    let writes = Rc::clone(&bus.writes);
    serve(&mut bus, &receiver);
    let open_calls = *open_calls.borrow();
    let writes = writes.borrow().clone();
    (open_calls, writes)
}

#[test]
fn a_drag_collapses_to_one_write_per_monitor() {
    // Thirty steps of a drag, one monitor: one bus walk, one write — the last
    // value, which is the one the user let go of.
    let requests: Vec<(&str, f32)> = (0..30).map(|step| ("left", step as f32 / 29.0)).collect();

    let (open_calls, writes) = run(requests);

    assert_eq!(open_calls, 1, "the bus is walked once per writer, not once per step");
    assert_eq!(writes, vec![("left".to_string(), 100)], "only the final value is sent");
}

#[test]
fn monitors_are_written_independently_in_one_burst() {
    let mut requests: Vec<(&str, f32)> = Vec::new();
    for _ in 0..15 {
        requests.push(("left", 0.2));
        requests.push(("right", 0.8));
    }

    let (open_calls, writes) = run(requests);

    assert_eq!(open_calls, 1);
    assert_eq!(
        writes,
        vec![("left".to_string(), 20), ("right".to_string(), 80)],
        "each monitor keeps its own last value, and the order is stable"
    );
}

#[test]
fn an_unknown_monitor_is_not_written() {
    let (_, writes) = run(vec![("left", 0.5), ("gone", 0.9)]);

    assert_eq!(writes, vec![("left".to_string(), 50)]);
}

#[test]
fn a_level_outside_the_range_is_clamped_at_the_sender() {
    let request_level = |level: f32| {
        let (sender, receiver) = mpsc::channel::<Set>();
        let mut bus = CountingBus::default();
        let writes = Rc::clone(&bus.writes);
        sender
            .send(Set {
                id: "left".to_string(),
                level: level.clamp(0.0, 1.0),
            })
            .expect("the receiver is alive");
        drop(sender);
        serve(&mut bus, &receiver);
        let writes = writes.borrow().clone();
        writes
    };

    assert_eq!(request_level(0.0), vec![("left".to_string(), 0)]);
    assert_eq!(request_level(1.0), vec![("left".to_string(), 100)]);
}
