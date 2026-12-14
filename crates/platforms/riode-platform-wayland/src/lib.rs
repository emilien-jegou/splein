// Single responsibility: Wayland layer-shell hosting for riode — the surfaces a shell draws into, and the loop they run on.

//! A platform, not a framework.
//!
//! This crate is the half of a Wayland app that core cannot write: it makes layer surfaces, owns the
//! protocol, and answers the four questions in [`riode_core::app::host::Host`]. Everything above that
//! — which window exists, what a close means, when to draw — is core's, and the same code path a
//! `winit` window takes. That is the whole of the seam: an app boots with
//!
//! ```ignore
//! let host = riode_platform_wayland::WaylandHost::new(
//!     riode_platform_wayland::LayerShell::new("dock")
//!         .surface(riode_platform_wayland::SurfacePolicy::BottomFixed {
//!             reserve: riode_platform_wayland::ExclusiveZone::SelfSize,
//!         }),
//! )?;
//! riode::app::App::config()
//!     .backend_factory(riode_engine_wgpu::create_backend)
//!     .run_on(view, Box::new(host));
//! ```
//!
//! and gets one surface per screen, popups that leave the window, and the compositor's own glass —
//! with no rasterizer, no swapchain and no hot-reload supervisor of its own, because those are not
//! platform concerns.
//!
//! Three things are this crate's and nobody else's: the layer shape a policy asks for
//! ([`SurfacePolicy`]), what a surface reserves ([`ExclusiveZone`]) and how many screens one
//! declaration covers ([`OutputPolicy`]). The protocol plumbing behind them — the riode hint
//! interfaces, the background effect, the drag source — is private, because a caller that named it
//! would be writing the host again.

mod background_effect;
mod client;
mod config;
mod create;
mod drag_out;
mod foreign_surface;
mod handlers;
mod hints;
mod host;
mod input;
mod item_hints;
mod open;
mod place;
mod poll;
mod px;
mod redraw;
mod stage;
mod surface;

pub use config::{ExclusiveZone, LayerShell, OutputPolicy, SurfacePolicy};
pub use host::{HostError, WaylandHost};
pub use stage::ComposedStage;
