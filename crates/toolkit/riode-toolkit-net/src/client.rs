// Responsibility: The shared client, its configuration, and the hook that installs it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_toolkit_common::{use_runtime, Shared};

use crate::request::Request;
use crate::transport::{Limits, TcpTransport, Transport};
use crate::url::Url;
use crate::wire::{Method, WireRequest};

/// Everything one client owns: where requests go and who may rewrite them.
pub struct ClientInner {
    pub(crate) base: Option<Url>,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) limits: Limits,
    pub(crate) transport: Rc<dyn Transport>,
    pub(crate) middleware: RefCell<Vec<Rc<dyn Fn(WireRequest) -> WireRequest>>>,
}

impl ClientInner {
    /// Runs the middleware chain in registration order.
    pub(crate) fn rewrite(&self, mut request: WireRequest) -> WireRequest {
        for layer in self.middleware.borrow().iter() {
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
pub struct Http(Shared<ClientInner>);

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
    pub fn middleware(&self, layer: impl Fn(WireRequest) -> WireRequest + 'static) {
        self.0.middleware.borrow_mut().push(Rc::new(layer));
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
        Request::new(self.0.rc(), method, path)
    }
}

/// The client builder, returned by [`use_http_client`].
pub struct HttpClient {
    base_url: Option<String>,
    headers: Vec<(String, String)>,
    limits: Limits,
    transport: Option<Rc<dyn Transport>>,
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
    }
}

impl HttpClient {
    /// Sets the prefix every relative path resolves against.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// Adds a default header to every request.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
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

    /// Sets the largest body worth buffering.
    pub fn max_body(mut self, bytes: u64) -> Self {
        self.limits.max_body = bytes;
        self
    }

    /// Replaces the transport (a test's loopback fake, or a TLS backend).
    pub fn transport(mut self, transport: impl Transport) -> Self {
        self.transport = Some(Rc::new(transport));
        self
    }

    /// Installs the client on the current runtime, returning a handle.
    pub fn call(self) -> Http {
        let runtime = use_runtime();
        let base = self.base_url.as_deref().and_then(|text| Url::parse(text).ok());
        if let Some(existing) = Shared::<ClientInner>::of(&runtime) {
            if base.is_some() && existing.base.is_some() && existing.base != base {
                tracing::warn!(
                    target: "riode::toolkit",
                    "use_http_client called twice with different base URLs; the first wins"
                );
            }
            return Http(existing);
        }
        let inner = ClientInner {
            base,
            headers: self.headers,
            limits: self.limits,
            transport: self
                .transport
                .unwrap_or_else(|| Rc::new(TcpTransport)),
            middleware: RefCell::new(Vec::new()),
        };
        Http(Shared::with(&runtime, move || inner))
    }
}
