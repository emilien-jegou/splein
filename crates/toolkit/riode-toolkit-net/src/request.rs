// Responsibility: The request builder, and the one place a request becomes IO.

use std::sync::Arc;

use riode_toolkit_common::Cancel;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::client::ClientInner;
use crate::error::{NetError, NetResult};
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
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    body_error: Option<NetError>,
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
        }
    }

    /// Adds a header.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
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
    pub fn bearer(mut self, token: &str) -> Self {
        self.headers
            .push(("authorization".to_string(), format!("bearer {token}")));
        self
    }

    /// Sets a JSON body, remembered as an error rather than breaking the chain.
    pub fn json<T: Serialize>(mut self, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(bytes) => {
                self.body = Some(bytes);
                if !self.has_header("content-type") {
                    self.headers
                        .push(("content-type".to_string(), "application/json".to_string()));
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

    fn has_header(&self, name: &str) -> bool {
        let wanted = name.to_ascii_lowercase();
        self.headers
            .iter()
            .any(|(key, _)| key.to_ascii_lowercase() == wanted)
    }

    /// Resolves everything into a transport-ready request.
    pub fn build(self) -> NetResult<WireRequest> {
        if let Some(error) = self.body_error {
            return Err(error);
        }

        let mut url = match &self.inner.base {
            Some(base) => base.resolve(&self.path)?,
            None => Url::parse(&self.path)?,
        };
        for (key, value) in &self.query {
            url.query = Some(match url.query.take() {
                Some(existing) if !existing.is_empty() => format!("{existing}&{key}={value}"),
                _ => format!("{key}={value}"),
            });
        }

        let mut headers = self.inner.headers.clone();
        headers.extend(self.headers);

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
        let wire = inner.transport.exchange(&request, cancel, inner.limits)?;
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
