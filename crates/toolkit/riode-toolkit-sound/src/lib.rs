// Responsibility: Facade of riode-toolkit-sound — the use_sound hook and its verbs.

mod dump;
mod head;
mod peaks;
mod types;

pub use dump::{parse_dump, parse_wpctl_defaults, DumpError};
pub use head::{Sound, SoundEvent};
pub use peaks::{Observation, PeakSample, Peaks};
pub use types::{NodeKind, SoundNode, VolumeProps};

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Availability, Bridge};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

/// How often the dump backend re-reads the graph. The native pipewire backend
/// replaces polling with the registry push model.
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// The sound head, live over the PipeWire graph (backend-cli: `pw-dump` +
/// `wpctl`). With no graph the head degrades; events feed through
/// [`Sound::handle`] only.
/// The sound graph, as a volume OSD would use it:
///
/// ```rust,no_run
/// use riode_toolkit_sound::{use_sound, Peaks};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let sound = use_sound(Rc::clone(&runtime));
///
/// sound.nodes().get();           // sinks, sources, streams
/// sound.default_sink().get();    // Option<String> node name
/// // per-channel peaks need the native `pipewire` feature (a meter tap);
/// // the head and its observation guard are backend-agnostic:
/// let peaks = Peaks::new(Rc::clone(&runtime), 2);
/// let _tap = peaks.observe();    // sampling runs while the guard lives
/// peaks.level(0);
/// ```
pub fn use_sound(runtime: Rc<RefCell<ReactiveRuntime>>) -> Sound {
    let sound = Sound::new(Rc::clone(&runtime));
    let (bridge, sender) = Bridge::channel();
    let apply = {
        let sound = sound.clone();
        move |event: &SoundEvent| sound.handle(event)
    };
    bridge.on_event(apply);
    let lease = riode_toolkit_common::Subscription::new(&runtime, Rc::new(move || bridge.pump()));
    thread::Builder::new()
        .name("riode-sound-dump".into())
        .spawn(move || run_dump_backend(sender))
        .expect("spawn sound dump backend");
    sound.with_lease(lease)
}

/// How long the backend waits after a failed tick before retrying. A
/// transient failure (daemon restart, tool hiccup) must not end monitoring.
const RETRY_INTERVAL: Duration = Duration::from_secs(1);

/// The dump backend loop: one `pw-dump` + `wpctl status` pair per tick,
/// marshalled through the bridge. A failed tick emits `Gone` (the head
/// degrades) and retries with a backoff — it never stops polling.
fn run_dump_backend(sender: riode_toolkit_common::BridgeSender<SoundEvent>) {
    loop {
        let nodes = match tick(run_pw_dump()) {
            Ok(nodes) => nodes,
            Err(error) => {
                tracing::warn!(target: "riode::toolkit", "sound: {error}");
                sender.emit(SoundEvent::Gone);
                thread::sleep(RETRY_INTERVAL);
                continue;
            }
        };
        let defaults = std::process::Command::new("wpctl")
            .arg("status")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .map(|status| parse_wpctl_defaults(&status))
            .unwrap_or((None, None));
        sender.emit(SoundEvent::Sync(nodes, defaults.0, defaults.1));
        thread::sleep(POLL_INTERVAL);
    }
}

/// One `pw-dump`, as the three outcomes a tick can have.
fn run_pw_dump() -> Result<String, DumpError> {
    match std::process::Command::new("pw-dump").output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        Ok(out) => Err(DumpError::Unavailable(format!("exited {}", out.status))),
        Err(error) => Err(DumpError::Unavailable(error.to_string())),
    }
}

/// What one tick concluded: the graph (possibly empty), or why there is none.
fn tick(dump: Result<String, DumpError>) -> Result<Vec<SoundNode>, DumpError> {
    parse_dump(&dump?)
}

/// Sets one node's volumes per channel (0..1, >1 is boost) — `pw-cli
/// set-param` on the node's Props. Fire-and-forget on a backend thread.
pub fn set_node_volume(node_id: u32, volumes: &[f32]) {
    let list = volumes
        .iter()
        .map(|volume| volume.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    thread::spawn(move || {
        run_pw_cli(
            &[
                "set-param",
                &node_id.to_string(),
                "Props",
                &format!("{{ channelVolumes: [ {list} ] }}"),
            ],
            "set volume",
        );
    });
}

/// Sets one node's mute flag. Fire-and-forget.
pub fn set_node_mute(node_id: u32, mute: bool) {
    thread::spawn(move || {
        run_pw_cli(
            &["set-param", &node_id.to_string(), "Props", &format!("{{ mute: {mute} }}")],
            "set mute",
        );
    });
}

/// Makes a node the default sink or source (`wpctl set-default`); requires
/// WirePlumber, which owns the default-routing decision.
///
/// There is no direction argument because the call has none: `wpctl set-default`
/// moves whichever default the node *is*, decided from the node's media class.
/// The old `kind` parameter was discarded — a mixer could ask for a `Source` on a
/// sink, get `Ok`, and have moved the sink default — so it is gone rather than
/// ignored.
pub fn set_default(node_id: u32) {
    thread::spawn(move || {
        run_pw_cli(&["set-default", &node_id.to_string()], "set default");
    });
}

/// Runs `pw-cli` (SPA-JSON param writes; `wpctl` has no `set-param`).
fn run_pw_cli(args: &[&str], what: &str) {
    match std::process::Command::new("pw-cli").args(args).output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => tracing::warn!(
            target: "riode::toolkit",
            "sound {what}: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(error) => tracing::warn!(target: "riode::toolkit", "sound {what}: {error}"),
    }
}

/// The head's availability, re-exported for hook ergonomics.
pub type SoundAvailability = Availability;

#[cfg(test)]
mod backend_tests {
    use super::*;

    #[test]
    fn a_valid_but_empty_graph_is_available_and_empty() {
        let runtime = std::rc::Rc::new(std::cell::RefCell::new(
            riode_core::reactive::ReactiveRuntime::new(),
        ));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let sound = Sound::new(std::rc::Rc::clone(&runtime));

        let nodes = tick(Ok("[]".to_string())).expect("an idle graph is a graph");
        assert!(nodes.is_empty());
        sound.handle(&SoundEvent::Sync(nodes, None, None));

        assert!(
            sound.availability().available().get(),
            "a pipewire with no nodes is present, not absent"
        );
        assert!(sound.nodes().get().is_empty());
    }

    #[test]
    fn a_failed_pw_dump_is_gone() {
        let failure = tick(Err(DumpError::Unavailable("no pw-dump".into())))
            .expect_err("a dump that did not run is not a graph");
        assert!(matches!(failure, DumpError::Unavailable(_)), "{failure:?}");

        let broken = tick(Ok("not json".to_string())).expect_err("a broken dump is not a graph");
        assert!(matches!(broken, DumpError::Json(_)), "{broken:?}");
    }
}
