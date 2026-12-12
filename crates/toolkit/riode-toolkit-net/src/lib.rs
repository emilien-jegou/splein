// Responsibility: Facade of riode-toolkit-net — blocking HTTP, its errors, and connectivity.

//! The transport half of the data toolkit: `riode-toolkit-query` knows nothing
//! about sockets, and this crate knows nothing about caching.
//!
//! - [`Http`]: the runtime's client — base URL, default headers, limits, and a
//!   request-rewriting middleware chain.
//! - [`Request`]: the builder. Path and query parameters are percent-encoded by
//!   construction; `send()` blocks, because the caller is always a backend
//!   thread in this family.
//! - [`Response`]: a non-2xx status is *not* an error unless the caller asks
//!   with `error_for_status()`.
//! - [`RetryPolicy`]: what a non-2xx is worth — 5xx and 429 wait out their
//!   `Retry-After` and try again, and a budget that is spent hands the last
//!   response back. Installed with `HttpClient::retry`, off by default because
//!   a retried request is a request the server sees twice.
//! - [`Transport`]: where a request goes. `TcpTransport` speaks HTTP/1.1 over
//!   `std::net` and links no TLS stack, so `https` reports the transport it needs
//!   rather than failing obscurely. `UreqBackend` (feature `ureq`) is that
//!   transport, rustls included.
//! - [`use_online`]: connectivity as a signal — [`Reachability`], three answers
//!   rather than a `bool`, so "cannot tell" is not reported as online.
//!
//! - [`Multipart`]: a `multipart/form-data` body, encoded with its boundary, for
//!   the one thing a shell still uploads.
//! - [`Coding`]: `content-encoding`, decoded at the transport boundary so a
//!   caller never sees a gzip header as content. Gzip and deflate, behind the
//!   `net-compression` feature (on by default); the `accept-encoding` the client
//!   sends and the decoder that answers it are the same switch.
//!
//! Refused, not deferred: `on_status` *callbacks* (the policy decides the
//! verdicts, not a user closure), a default-on cookie jar, brotli (a heavier
//! dependency, and the servers this family talks to send gzip), and HTTP/2. Each
//! is listed in `docs/research/desired-more-toolkit-api.md` §3.9.
//!
//! ```rust,no_run
//! # use std::cell::RefCell;
//! # use std::rc::Rc;
//! # use riode_core::reactive::hooks::Cx;
//! # use riode_core::reactive::{ambient_guard, ReactiveRuntime};
//! use riode_toolkit_common::Cancel;
//! use riode_toolkit_net::{use_http_client, NetError, Url};
//! # let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
//! # let _ambient = ambient_guard(&runtime);
//! # let cx = Cx::new(Rc::clone(&runtime));
//! # use std::time::Duration;
//! # #[derive(serde::Deserialize)]
//! # struct Health { ok: bool }
//! # cx.enter_keyed("shell", || {
//! let http = use_http_client()
//!     .base_url(Url::parse("https://api.example.com").expect("a literal url"))
//!     // A default header is parsed, not spelled: this builder cannot refuse.
//!     .header("accept".parse()?, "application/json".parse()?)
//!     .timeout(Duration::from_secs(10))
//!     .call();
//!
//! // One call site, blocking, cancellable: a non-2xx is a value here, not a panic.
//! let response = http.get("/status").send(&Cancel::never())?;
//! response.status();                       // 200
//! response.error_for_status()?.json::<Health>()?;
//! # Ok::<(), NetError>(())
//! # }).expect("the snippet compiles");
//! ```

/// The `body` module.
pub mod body;
/// The `authority` module.
pub mod authority;
/// The `client` module.
pub mod client;
/// The `connectivity` module.
pub mod connectivity;
/// The `encoding` module.
pub mod encoding;
/// The `error` module.
pub mod error;
/// The `header` module.
pub mod header;
/// The `parse` module.
pub mod parse;
/// The `request` module.
pub mod request;
/// The `response` module.
pub mod response;
/// The `target` module.
pub mod target;
/// The `transport` module.
pub mod transport;
/// The `url` module.
pub mod url;
/// The `wire` module.
pub mod wire;

pub use authority::Authority;
pub use body::{decode, Framing};
pub use client::{use_http_client, ClientInner, Http, HttpClient};
pub use connectivity::{route_table_reachability, use_online, OnlineProbe, Reachability, RouteProbe};
pub use encoding::Coding;
pub use error::{NetError, NetResult, Phase};
pub use header::{pair, HeaderName, HeaderValue};
pub use request::Request;
pub use response::Response;
pub use target::RequestTarget;
pub use transport::{Limits, TcpTransport, Transport};
pub use url::{encode, Scheme, Url};
pub use wire::{Method, WireRequest, WireResponse};

/// The `backend` module.
pub mod backend;
/// The `http_date` module.
pub mod http_date;
/// The `multipart` module.
pub mod multipart;
/// The `middleware` module.
pub mod middleware;

#[cfg(feature = "ureq")]
pub use backend::UreqBackend;
pub use http_date::{BadDate, HttpDate};
pub use middleware::{
    exchange_with_retry, retry_after, MiddlewareError, Retry, RetryPolicy,
};
pub use multipart::Multipart;
