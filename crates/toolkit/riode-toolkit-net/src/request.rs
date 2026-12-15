// Responsibility: The request builder, and the one place a request becomes IO.

use std::sync::Arc;

use riode_toolkit_common::Cancel;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::client::ClientInner;
use crate::error::{NetError, NetResult};
use crate::header::{pair, HeaderName, HeaderValue};
use crate::middleware::exchange_with_retry;
use crate::multipart::Multipart;
use crate::response::Response;
use crate::url::{encode, Url};
use crate::wire::{Method, WireRequest};

/// A request under construction.
///
/// Path and query parameters are percent-encoded by construction: a value with
/// `&`, `=` or a space means something else in a URL, and a builder that lets
/// the caller spell that wrong is a builder that silently changes requests.
pub struct Request {
    inner: Arc<ClientInner>,
    method: Method,
    path: String,
    headers: Vec<(HeaderName, HeaderValue)>,
    query: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    body_error: Option<NetError>,
    header_error: Option<NetError>,
}

impl Request {
    pub(crate) fn new(inner: Arc<ClientInner>, method: Method, path: String) -> Self {
        Self {
            inner,
            method,
            path,
            headers: Vec::new(),
            query: Vec::new(),
            body: None,
            body_error: None,
            header_error: None,
        }
    }

    /// Adds a header, replacing a client default of the same name.
    ///
    /// A name or value the grammar refuses is remembered, like a body that did
    /// not serialise, and [`build`](Self::build) reports it: a builder chain
    /// that returns `Result` from every step is unusable, and the refusal has to
    /// reach the caller *somewhere* before a socket exists. The stored pair is
    /// parsed, so there is nothing left to re-check at the writer.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        match pair(name, value) {
            Ok(pair) => self.headers.push(pair),
            Err(error) => self.header_error = self.header_error.or(Some(error)),
        }
        self
    }

    /// Fills a `{name}` slot in the path, percent-encoded.
    pub fn path(mut self, name: &str, value: &str) -> Self {
        let slot = format!("{{{name}}}");
        self.path = self.path.replace(&slot, &encode(value));
        self
    }

    /// Adds a query parameter, percent-encoded.
    pub fn query(mut self, key: &str, value: &str) -> Self {
        self.query.push((encode(key), encode(value)));
        self
    }

    /// Sets `authorization: bearer …`.
    ///
    /// Through the same door as any other header: a token is caller text, and a
    /// token holding a newline is exactly the injection this crate refuses.
    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", &format!("bearer {token}"))
    }

    /// Sets a JSON body, remembered as an error rather than breaking the chain.
    pub fn json<T: Serialize>(mut self, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(bytes) => {
                self.body = Some(bytes);
                if !self.has_header("content-type") {
                    self = self.header("content-type", "application/json");
                }
            }
            Err(error) => self.body_error = Some(NetError::Decode(error.to_string())),
        }
        self
    }

    /// Sets a text body.
    pub fn text(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into().into_bytes());
        self
    }

    /// Sets a raw body.
    pub fn bytes(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }

    /// Sets a `multipart/form-data` body, and the `content-type` that announces its boundary.
    ///
    /// The two cannot be set separately: the boundary lives in the header and delimits the body, so
    /// a caller that set one and forgot the other would send bytes no server can split. A field
    /// name or filename the grammar refuses is remembered and reported by
    /// [`build`](Self::build), like a body that did not serialise.
    pub fn multipart(mut self, multipart: Multipart) -> Self {
        match multipart.encode() {
            Ok((body, content_type)) => {
                self.body = Some(body);
                self = self.header("content-type", &content_type);
            }
            Err(error) => self.body_error = self.body_error.or(Some(error)),
        }
        self
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers.iter().any(|(key, _)| key.is(name))
    }

    /// Resolves everything into a transport-ready request.
    pub fn build(self) -> NetResult<WireRequest> {
        if let Some(error) = self.body_error.or(self.header_error) {
            return Err(error);
        }

        let mut url = match &self.inner.base {
            Some(base) => base.resolve(&self.path)?,
            None => Url::parse(&self.path)?,
        };
        for (key, value) in &self.query {
            url.push_pair(&format!("{key}={value}"))?;
        }

        // A request header replaces the client default of the same name rather than joining it. Two
        // `accept-encoding` values are not a narrower request, they are a different one: a server
        // that saw `gzip, deflate, identity` would be reading a promise nobody made.
        let mut headers = self.inner.headers.clone();
        for pair in self.headers {
            match headers
                .iter_mut()
                .find(|(name, _)| name.is(pair.0.as_str()))
            {
                Some(slot) => *slot = pair,
                None => headers.push(pair),
            }
        }

        Ok(WireRequest {
            method: self.method,
            url,
            headers,
            body: self.body,
        })
    }

    /// Sends the request. Blocking: the caller is a backend thread.
    #[tracing::instrument(skip_all)]
    pub fn send(self, cancel: &Cancel) -> NetResult<Response> {
        // The client is cloned before `build` consumes the request: everything
        // a send needs (limits, transport, middleware) lives on the client.
        let inner = Arc::clone(&self.inner);
        let request = inner.rewrite(self.build()?);
        // One attempt unless a policy is installed: the policy decides what a non-2xx is worth,
        // and a spent budget hands the response back rather than an error, because the caller
        // asked for the response and a non-2xx is a value here.
        let wire = match inner.retry.as_ref() {
            Some(policy) => exchange_with_retry()
                .policy(policy)
                .transport(inner.transport.as_ref())
                .request(&request)
                .cancel(cancel)
                .limits(inner.limits)
                .call()?,
            None => inner.transport.exchange(&request, cancel, inner.limits)?,
        };
        Ok(Response::new(wire))
    }

    /// Sends and decodes the body as JSON.
    pub fn send_json<T: DeserializeOwned>(self, cancel: &Cancel) -> NetResult<T> {
        self.send(cancel)?.json()
    }

    /// Sends and returns the body as text.
    pub fn send_text(self, cancel: &Cancel) -> NetResult<String> {
        Ok(self.send(cancel)?.text())
    }

    /// Sends and returns the status, discarding the body.
    pub fn send_status(self, cancel: &Cancel) -> NetResult<u16> {
        Ok(self.send(cancel)?.status())
    }
}
