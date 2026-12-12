// Responsibility: The shared client, its configuration, and the hook that installs it.

use parking_lot::RwLock;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use riode_toolkit_common::{use_runtime, Runtime, Shared};

use crate::header::{HeaderName, HeaderValue};
use crate::middleware::RetryPolicy;
use crate::request::Request;
use crate::transport::{Limits, TcpTransport, Transport};
use crate::url::Url;
use crate::wire::{Method, WireRequest};

/// Everything one client owns: where requests go and who may rewrite them.
pub struct ClientInner {
    pub(crate) base: Option<Url>,
    pub(crate) headers: Vec<(HeaderName, HeaderValue)>,
    pub(crate) limits: Limits,
    pub(crate) transport: Arc<dyn Transport>,
    pub(crate) middleware: RwLock<Vec<Middleware>>,
    /// Installed by [`HttpClient::retry`]; absent means one attempt per send.
    pub(crate) retry: Option<RetryPolicy>,
}

/// One middleware step: request in, request out.
pub(crate) type Middleware = Arc<dyn Fn(WireRequest) -> WireRequest + Send + Sync>;

impl ClientInner {
    /// Runs the middleware chain in registration order.
    pub(crate) fn rewrite(&self, mut request: WireRequest) -> WireRequest {
        let layers = self
            .middleware
            .read()
            .clone();
        for layer in layers {
            request = layer(request);
        }
        request
    }
}

/// A cheap handle over the runtime's client.
///
/// `Clone` is a refcount bump, so every component asks for the same client and
/// the same limits — two clients with different timeouts sharing one pool is
/// the kind of ambiguity that surfaces as a mystery timeout.
#[derive(Clone)]
pub struct Http(Arc<ClientInner>);

// `Send`/`Sync` are the point: a query fetch runs on a worker thread and must
// be able to carry the client into it. Everything the inner holds is
// thread-safe by construction (an `Arc` transport, an `RwLock` chain).

impl Http {
    /// A `GET` request against `path`, resolved against the base URL.
    pub fn get(&self, path: impl Into<String>) -> Request {
        self.request(Method::Get, path.into())
    }

    /// A `POST` request.
    pub fn post(&self, path: impl Into<String>) -> Request {
        self.request(Method::Post, path.into())
    }

    /// A `PUT` request.
    pub fn put(&self, path: impl Into<String>) -> Request {
        self.request(Method::Put, path.into())
    }

    /// A `PATCH` request.
    pub fn patch(&self, path: impl Into<String>) -> Request {
        self.request(Method::Patch, path.into())
    }

    /// A `DELETE` request.
    pub fn delete(&self, path: impl Into<String>) -> Request {
        self.request(Method::Delete, path.into())
    }

    /// A `HEAD` request.
    pub fn head(&self, path: impl Into<String>) -> Request {
        self.request(Method::Head, path.into())
    }

    /// Appends a request-rewriting layer, run in registration order.
    ///
    /// Not a global interceptor registry: a mutable process-wide chain cannot
    /// be tested hermetically (two tests mutate it in either order), and the
    /// auth case it exists for belongs to whoever owns the token.
    pub fn middleware(&self, layer: impl Fn(WireRequest) -> WireRequest + Send + Sync + 'static) {
        self.0
            .middleware
            .write()
            .push(Arc::new(layer));
    }

    /// The configured base URL, if any.
    pub fn base_url(&self) -> Option<&Url> {
        self.0.base.as_ref()
    }

    /// The limits this client runs under.
    pub fn limits(&self) -> Limits {
        self.0.limits
    }

    fn request(&self, method: Method, path: String) -> Request {
        Request::new(Arc::clone(&self.0), method, path)
    }
}

/// The client builder, returned by [`use_http_client`].
pub struct HttpClient {
    base_url: Option<Url>,
    headers: Vec<(HeaderName, HeaderValue)>,
    limits: Limits,
    transport: Option<Arc<dyn Transport>>,
    retry: Option<RetryPolicy>,
}

/// The runtime's HTTP client, configured on first use.
///
/// Calling this twice with different builders is a dev-time warning (the first
/// one wins): the client is shared, so a second configuration cannot apply.
pub fn use_http_client() -> HttpClient {
    HttpClient {
        base_url: None,
        headers: Vec::new(),
        limits: Limits::default(),
        transport: None,
        retry: None,
    }
}

impl HttpClient {
    /// Sets the prefix every relative path resolves against.
    ///
    /// Takes the parsed URL, for the same reason [`HttpClient::header`] takes a
    /// parsed header name: this builder has no error channel, so a string door
    /// could only store something it might fail to understand. It used to do
    /// exactly that — the text was kept and parsed at installation, and a URL
    /// that did not parse became "no base URL", so every relative request quietly
    /// stopped being relative and failed somewhere else. Parsing at the call is
    /// where the failure can still name the argument.
    pub fn base_url(mut self, url: Url) -> Self {
        self.base_url = Some(url);
        self
    }

    /// Adds a default header to every request.
    ///
    /// Takes the parsed pair, because this builder has no error channel:
    /// [`call`](Self::call) installs a client and cannot refuse one, so the only
    /// way for a default header to be unrepresentable-when-wrong is for the
    /// caller to have parsed it: `"accept".parse::<HeaderName>()`.
    pub fn header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.headers.push((name, value));
        self
    }

    /// Sets the read deadline (headers and each body chunk).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.limits.read = timeout;
        self
    }

    /// Sets the connect deadline.
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.limits.connect = timeout;
        self
    }

    /// Sets the deadline for the whole exchange, resolution included.
    ///
    /// [`timeout`](Self::timeout) bounds one read; this bounds their sum, which is what a peer that
    /// dribbles a byte at a time can stretch indefinitely. Set it above `timeout`, or the first read
    /// is the thing that expires.
    pub fn total_timeout(mut self, timeout: Duration) -> Self {
        self.limits.total = timeout;
        self
    }

    /// Sets the largest body worth buffering.
    pub fn max_body(mut self, bytes: u64) -> Self {
        self.limits.max_body = bytes;
        self
    }

    /// Replaces the transport (a test's loopback fake, or a TLS backend).
    pub fn transport(mut self, transport: impl Transport) -> Self {
        self.transport = Some(Arc::new(transport));
        self
    }

    /// Retries a non-2xx the policy considers worth another attempt, inside [`Request::send`].
    ///
    /// Off by default, and deliberately so: a retried request is a request the server sees twice,
    /// and only the caller knows whether that is safe for its method. When the policy's budget is
    /// spent, `send` returns the last response rather than an error — a non-2xx is a value in this
    /// crate, and the last thing the server said is the answer.
    pub fn retry(mut self, policy: RetryPolicy) -> Self {
        self.retry = Some(policy);
        self
    }

    /// Installs the client on the current runtime, returning a handle.
    pub fn call(self) -> Http {
        self.install(&use_runtime())
    }

    /// Installs the client on `runtime`, returning a handle.
    ///
    /// The door [`call`](Self::call) is the ambient shorthand for: a component body's only name for
    /// its runtime is the context, and a test that holds one installs the client here with no guard.
    /// One client per runtime — a second installation cannot apply, which is what the warning below
    /// is about.
    pub fn install(self, runtime: &Runtime) -> Http {
        let runtime = Rc::clone(runtime);
        let base = self.base_url;
        if let Some(existing) = Shared::<Arc<ClientInner>>::of(&runtime) {
            // The client is shared, so a second configuration cannot apply —
            // warn about any part that differs, not just the base URL, or the
            // dropped timeout/transport surfaces as a mystery behavior.
            let different_base = base != existing.base;
            let different_headers = self.headers != existing.headers;
            let different_limits = self.limits != existing.limits;
            let different_transport = !transport_matches(&existing.transport, self.transport.as_deref());
            let different_retry = self.retry.is_some() != existing.retry.is_some()
                || self
                    .retry
                    .as_ref()
                    .zip(existing.retry.as_ref())
                    .is_some_and(|(mine, installed)| mine.max_retry_demands != installed.max_retry_demands);
            if different_base
                || different_headers
                || different_limits
                || different_transport
                || different_retry
            {
                tracing::warn!(
                    target: "riode::toolkit",
                    "use_http_client called again with a different configuration \
                     (base: {different_base}, headers: {different_headers}, \
                     limits: {different_limits}, transport: {different_transport}, \
                     retry: {different_retry}); the first wins"
                );
            }
            return Http((*existing).clone());
        }
        // The advertisement and the decoder are one switch: `Coding::accepted` is `None` in a build
        // with no decoder, and then no header claims otherwise. A caller who set their own
        // `accept-encoding` keeps it — theirs is the narrower promise.
        let mut headers = self.headers;
        if let Some(accepted) = crate::encoding::Coding::accepted() {
            if !headers.iter().any(|(name, _)| name.is("accept-encoding")) {
                if let Ok(value) = accepted.parse() {
                    headers.push(("accept-encoding".parse().expect("a literal header name"), value));
                }
            }
        }
        let inner = ClientInner {
            base,
            headers,
            limits: self.limits,
            transport: self
                .transport
                .unwrap_or_else(|| Arc::new(TcpTransport::new())),
            middleware: RwLock::new(Vec::new()),
            retry: self.retry,
        };
        let shared = Shared::with(&runtime, move || Arc::new(inner));
        Http((*shared).clone())
    }
}

/// Whether the installed transport is the same as the candidate's: an explicit
/// candidate must be the very same object; no candidate counts as matching only
/// the default `TcpTransport` (identified by concrete type, since the trait
/// object carries no `Any`).
fn transport_matches(installed: &Arc<dyn Transport>, candidate: Option<&dyn Transport>) -> bool {
    match candidate {
        Some(candidate) => std::any::type_name_of_val(candidate)
            == std::any::type_name_of_val(installed.as_ref()),
        None => std::any::type_name_of_val(installed.as_ref()) == std::any::type_name::<TcpTransport>(),
    }
}
