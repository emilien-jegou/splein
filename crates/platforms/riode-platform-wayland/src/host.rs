// Responsibility: The loop a layer-shell app runs on — the wait, the events, and every answer core asks a host for.

//! The whole of the platform, and nothing above it.
//!
//! Everything here that core cares about is a translation: a compositor event becomes a [`HostEvent`],
//! and the borrowed view answers the four questions core cannot. Nothing above this file names a layer
//! surface — which is the point of the seam, and the reason this host is a hundred lines of policy
//! around [`Client`] rather than the three thousand it used to be.
//!
//! The loop's shape is core's, not this file's: `Ready` once, then `AboutToWait` whenever the queue is
//! empty, and core says when to wake. What this file adds is the two descriptors that wait — the
//! compositor's, and a socket a worker thread writes one byte to.

use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::data_device_manager::DataDeviceManagerState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue};

use riode_core::app::host::{EventSink, Host, HostEvent, HostLoop, Waker};
use riode_core::app::popup::PopupRequest;
use riode_core::app::surface::{Surface, SurfaceId};
use riode_core::app::window::{WindowId, WindowOptions};
use riode_core::input::DragPayload;

use super::background_effect::bind_manager;
use super::client::{Client, ClientBoot};
use super::config::LayerShell as Config;
use super::item_hints::{bind_item_manager, RiodeItemManagerV1};
use super::poll::{self, Wake};
use super::redraw::Redraw;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;

/// Anything a boot can refuse: no compositor, no layer shell, no socket.
pub type HostError = Box<dyn std::error::Error>;

/// A layer-shell host: one app, one surface per screen, and the loop they run on.
pub struct WaylandHost {
    client: Client,
    queue: EventQueue<Client>,
    wake: WakePipe,
    exit: bool,
    /// When core wants to be woken with nothing to wake it.
    deadline: Option<Instant>,
}

impl WaylandHost {
    /// Connects, binds what the app needs, and answers a host that is ready to run.
    ///
    /// The two globals that are *not* optional are the compositor and the layer shell: without either
    /// there is no surface to make and nothing to boot. The two the riode plugin adds are warnings —
    /// an overlay without the plugin draws without glass, which is a plainer picture, not a failure.
    pub fn new(config: Config) -> Result<Self, HostError> {
        let conn = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<Client>(&conn)?;
        let qh = queue.handle();

        let compositor = CompositorState::bind(&globals, &qh)?;
        let layer_shell = LayerShell::bind(&globals, &qh)?;
        let seat = SeatState::new(&globals, &qh);
        let output = OutputState::new(&globals, &qh);
        let namespace = config.namespace().to_owned();
        let (data_device_manager, effect_manager, item_manager) =
            optional(&globals, &qh, &namespace);

        let wake = WakePipe::new()?;
        let redraw = Redraw::new(wake.waker());
        let client = Client::new(ClientBoot {
            display: conn.display(),
            qh,
            registry: RegistryState::new(&globals),
            compositor,
            layer_shell,
            seat,
            output,
            data_device_manager,
            effect_manager,
            item_manager,
            config,
            redraw,
        });
        Ok(Self {
            client,
            queue,
            wake,
            exit: false,
            deadline: None,
        })
    }

    /// Empties the outbox and the redraw queue into the loop's sink.
    fn deliver(&mut self, on_event: &mut EventSink) {
        for event in std::mem::take(&mut self.client.outbox) {
            on_event(self, event);
            if self.exit {
                return;
            }
        }
        for surface in self.client.redraw.drain() {
            on_event(
                self,
                HostEvent::Input {
                    surface,
                    event: riode_core::app::input::InputEvent::Redraw,
                },
            );
            if self.exit {
                return;
            }
        }
    }
}

/// The globals the plugin adds: the compositor's glass, the shape hint, and the drag source.
///
/// All three are hints on a surface rather than reasons to fail a boot, so each missing one is a
/// warning naming the interface, and the surface the app asked for still opens.
fn optional(
    globals: &wayland_client::globals::GlobalList,
    qh: &wayland_client::QueueHandle<Client>,
    namespace: &str,
) -> (
    Option<DataDeviceManagerState>,
    Option<ExtBackgroundEffectManagerV1>,
    Option<RiodeItemManagerV1>,
) {
    let data_device_manager = DataDeviceManagerState::bind(globals, qh)
        .map_err(|error| tracing::warn!("{namespace}: no wl_data_device_manager ({error:?})"))
        .ok();
    let effect_manager = bind_manager(globals, qh)
        .map_err(|error| tracing::warn!("{namespace}: no ext-background-effect-v1 ({error:?})"))
        .ok();
    let item_manager = bind_item_manager(globals, qh)
        .map_err(|error| tracing::warn!("{namespace}: no riode-item-v1 ({error:?})"))
        .ok();
    (data_device_manager, effect_manager, item_manager)
}

impl Host for WaylandHost {
    fn open(&mut self, window: WindowId, options: &WindowOptions) -> Option<Arc<dyn Surface>> {
        self.client.open(window, options)
    }

    fn open_popup(&mut self, request: &PopupRequest) -> Option<Arc<dyn Surface>> {
        self.client.open_popup(request)
    }

    /// This host makes popups, so the DSL lowers `<popup>` to a surface of its own.
    ///
    /// The fallback it replaces is an overlay *inside* the parent's rect, which cannot leave the
    /// window; a layer surface can, and that is the whole reason this member is answered truthfully.
    fn popup_surfaces(&self) -> bool {
        true
    }

    fn surfaces(&self) -> u32 {
        self.client.surface_count()
    }

    fn waker(&self) -> Waker {
        self.wake.waker()
    }

    fn exit(&mut self) {
        self.exit = true;
    }

    fn wake_after(&mut self, at: Option<Instant>) {
        self.deadline = at;
    }

    fn drag_out(&mut self, surface: SurfaceId, payload: DragPayload) -> bool {
        self.client.drag_out(surface, payload)
    }
}

impl HostLoop for WaylandHost {
    fn waker(&self) -> Waker {
        self.wake.waker()
    }

    fn run(self: Box<Self>, mut on_event: EventSink) {
        let mut host = *self;
        // The globals arrive on the first round trip, and `surfaces()` is asked before the first
        // window exists — so it has to happen here rather than lazily inside `open`.
        if let Err(error) = host.queue.roundtrip(&mut host.client) {
            tracing::error!("wayland: the compositor's globals could not be read: {error}");
            return;
        }
        on_event(&mut host, HostEvent::Ready);
        while !host.exit {
            if let Err(error) = host.queue.dispatch_pending(&mut host.client) {
                tracing::error!("wayland: an event could not be dispatched: {error}");
                break;
            }
            host.deliver(&mut on_event);
            if host.exit {
                break;
            }
            on_event(&mut host, HostEvent::AboutToWait);
            if host.exit {
                break;
            }
            if let Err(error) = host.queue.flush() {
                tracing::error!("wayland: the connection could not be flushed: {error}");
                break;
            }
            match host.wait() {
                Wake::Failed(error) => {
                    tracing::error!("wayland: the connection is gone: {error}");
                    break;
                }
                Wake::Signal => on_event(&mut host, HostEvent::Wake),
                Wake::Connection | Wake::Timeout | Wake::Interrupted => {}
            }
        }
        on_event(&mut host, HostEvent::Exiting);
    }
}

impl WaylandHost {
    /// Blocks until the compositor has events, the wake socket is written, or the deadline passes.
    fn wait(&mut self) -> Wake {
        let timeout = self
            .deadline
            .take()
            .map(|at| at.saturating_duration_since(Instant::now()));
        // No guard means events are already queued: there is nothing to wait for, and the next lap
        // dispatches them.
        let Some(guard) = self.queue.prepare_read() else {
            return Wake::Timeout;
        };
        let wake = poll::wait_on(guard.connection_fd(), self.wake.read.as_fd(), timeout);
        match wake {
            Wake::Connection => match guard.read() {
                Ok(_) => Wake::Connection,
                Err(error) => Wake::Failed(std::io::Error::other(error.to_string())),
            },
            other => {
                // Dropping the guard releases the read lock without reading, which is what a lap that
                // woke for its own socket owes the queue.
                drop(guard);
                if matches!(other, Wake::Signal) {
                    self.wake.drain();
                }
                other
            }
        }
    }
}

/// The socket a worker thread wakes the loop through.
///
/// A `pipe` in all but name: one byte in, and the loop drains it. A socket pair rather than `pipe(2)`
/// because std already has one that is safe to share and cheap to read from.
struct WakePipe {
    read: UnixStream,
    sender: Arc<Mutex<UnixStream>>,
}

impl WakePipe {
    fn new() -> std::io::Result<Self> {
        let (read, write) = UnixStream::pair()?;
        read.set_nonblocking(true)?;
        write.set_nonblocking(true)?;
        Ok(Self {
            read,
            sender: Arc::new(Mutex::new(write)),
        })
    }

    /// A handle that wakes this loop from anywhere, valid before it starts.
    fn waker(&self) -> Waker {
        let sender = Arc::clone(&self.sender);
        Waker::new(move || {
            if let Ok(mut stream) = sender.lock() {
                // A full socket means a wake is already pending, which is the same instruction.
                _ = stream.write_all(&[1]);
            }
        })
    }

    /// Empties the socket.
    fn drain(&self) {
        let mut scratch = [0_u8; 64];
        loop {
            match (&self.read).read(&mut scratch) {
                Ok(0) => return,
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(_) => return,
            }
        }
    }
}

#[cfg(test)]
mod wake_tests {
    use super::WakePipe;

    /// A wake is a byte the loop can read, and draining empties it — the whole contract between a
    /// worker thread and a loop that is asleep on two descriptors.
    #[test]
    fn a_wake_is_a_byte_and_a_drain() {
        let pipe = WakePipe::new().expect("a socket pair");
        let waker = pipe.waker();
        waker.wake();
        waker.wake();
        pipe.drain();
        // Draining an empty socket is not an error: a lap that woke for its socket may find nothing
        // left, because a delivery path drained it first.
        pipe.drain();
    }
}
