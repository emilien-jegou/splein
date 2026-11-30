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
//! - [`Transport`]: where a request goes. `TcpTransport` speaks HTTP/1.1 over
//!   `std::net`; TLS is a backend decision (`net-backend-tls`) that is not made
//!   here, so `https` reports that honestly instead of failing obscurely.
//! - [`use_online`]: connectivity as a signal, for `refetch_on_reconnect`.
//!
//! Deferred: `on_status` retry hooks, multipart bodies, cookie jars, compression
//! and HTTP/2 — each is listed in `desired-more-toolkit-api.md` §3.9.

pub mod client;
pub mod connectivity;
pub mod error;
pub mod parse;
pub mod request;
pub mod response;
pub mod transport;
pub mod url;
pub mod wire;

pub use client::{use_http_client, ClientInner, Http, HttpClient};
pub use connectivity::{use_online, Connectivity, RouteProbe};
pub use error::{NetError, NetResult, Phase};
pub use request::Request;
pub use response::Response;
pub use transport::{Limits, TcpTransport, Transport};
pub use url::{encode, Url};
pub use wire::{Method, WireRequest, WireResponse};
