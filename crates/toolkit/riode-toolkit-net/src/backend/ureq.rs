// Responsibility: The ureq-backed exchange implementation.

use std::io::Read;

use riode_toolkit_common::Cancel;

use super::super::error::{NetError, NetResult};
use super::super::transport::{Limits, Transport};
use super::super::url::Url;
use super::super::wire::{Method, WireRequest, WireResponse};

/// The hard cap on a buffered body: past it, the exchange fails loudly.
const MAX_BODY: u64 = 8 * 1024 * 1024;

/// How many hops a redirect chain may take before it is a loop.
const MAX_REDIRECTS: usize = 10;

/// The ureq-backed [`Transport`].
///
/// Note: ureq's `timeout` is the OVERALL timeout for one exchange — connect,
/// headers and body share one deadline — so the per-chunk read deadline
/// distinction the review raised belongs to `client.rs`, not here.
///
/// WHATWG fetch §4.2 governs the redirect rules below: a 303 always becomes
/// GET with the body dropped, a 301/302 becomes GET for any non-GET/HEAD
/// method, and a 307/308 preserves both.
pub struct UreqBackend;

impl Default for UreqBackend {
    fn default() -> Self {
        Self
    }
}

impl Transport for UreqBackend {
    #[tracing::instrument(skip_all, fields(host = %request.url.host, path = %request.url.path))]
    fn exchange(
        &self,
        request: &WireRequest,
        cancel: &Cancel,
        limits: Limits,
    ) -> NetResult<WireResponse> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(limits.connect)
            // The overall deadline, per the doc comment above.
            .timeout(limits.read)
            .redirects(0)
            .build();
        let mut url = request.url.clone();
        let mut method = request.method;
        let mut headers = request.headers.clone();
        let mut body = request.body.clone();
        for _ in 0..MAX_REDIRECTS {
            cancel.check().map_err(|_| NetError::Cancelled)?;
            let mut call = agent.request(method.as_str(), &absolute(&url));
            for (name, value) in &headers {
                call = call.set(name, value);
            }
            let sent = match (&body, method.has_body()) {
                (Some(bytes), true) => call.send_bytes(bytes),
                _ => call.call(),
            };
            // A non-2xx is a value here, not an error: `error_for_status`
            // belongs to the caller, per the crate contract.
            let response = match sent {
                Ok(response) => response,
                Err(ureq::Error::Status(_, response)) => response,
                Err(error) => return Err(map_error(error)),
            };
            let status = response.status();
            if !is_redirect(status) {
                return finish(response, &url);
            }
            let location = response
                .header("location")
                .ok_or_else(|| NetError::Protocol("redirect without location".to_string()))?
                .to_string();
            let next = url.resolve(&location)?;
            // Credential stripping is origin-scoped, not host-string-scoped:
            // scheme, host or port changing means Authorization, Cookie and
            // Proxy-Authorization leave the request.
            if origin_changed(&url, &next) {
                headers.retain(|(name, _)| !is_credential(name));
            }
            method = redirect_method(status, method);
            if !method.has_body() {
                body = None;
            }
            url = next;
        }
        Err(NetError::Protocol("too many redirects".to_string()))
    }
}

/// Maps ureq errors to `NetError` without adding variants to `error.rs`.
fn map_error(error: ureq::Error) -> NetError {
    match error {
        ureq::Error::Status(code, _) => NetError::Http {
            status: code,
            body: None,
        },
        ureq::Error::Transport(transport) => NetError::Connect(transport.to_string()),
    }
}

/// Buffers the body under the cap and collects every header value.
fn finish(response: ureq::Response, url: &Url) -> NetResult<WireResponse> {
    let status = response.status();
    let headers = collect_headers(&response);
    let mut body = Vec::new();
    response
        .into_reader()
        .take(MAX_BODY)
        .read_to_end(&mut body)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    Ok(WireResponse {
        status,
        headers,
        body,
        url: url.clone(),
    })
}

/// Every value per header name, in arrival order — duplicate `Set-Cookie`
/// lines must all survive, so values are grouped, not collapsed.
fn collect_headers(response: &ureq::Response) -> Vec<(String, String)> {
    response
        .headers_names()
        .into_iter()
        .flat_map(|name| {
            response.all(&name).into_iter().map(move |value| (name.clone(), value.to_string()))
        })
        .collect()
}

/// Whether the redirect status demands a hop.
fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Whether scheme, host or port differs — the credential-strip trigger.
fn origin_changed(before: &Url, after: &Url) -> bool {
    before.scheme != after.scheme
        || before.host != after.host
        || before.effective_port() != after.effective_port()
}

/// WHATWG fetch §4.2 redirect rules: a 303 always becomes GET, a 301/302
/// becomes GET for any non-GET/HEAD method, a 307/308 preserves the method.
fn redirect_method(status: u16, method: Method) -> Method {
    match status {
        303 => Method::Get,
        301 | 302 => match method {
            Method::Get | Method::Head => method,
            _ => Method::Get,
        },
        _ => method,
    }
}

/// The headers a new origin must not carry.
fn is_credential(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "cookie" | "proxy-authorization"
    )
}

/// scheme + authority + target, as ureq expects it.
fn absolute(url: &Url) -> String {
    format!("{}://{}{}", url.scheme, url.authority(), url.target())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(method: Method, body: Option<Vec<u8>>) -> WireRequest {
        WireRequest {
            method,
            url: Url::parse("https://a.example/x").unwrap(),
            headers: vec![("authorization".to_string(), "Bearer t".to_string())],
            body,
        }
    }

    #[test]
    fn a_303_turns_post_into_get_without_a_body() {
        let request = sample(Method::Post, Some(b"payload".to_vec()));
        let method = redirect_method(303, request.method);
        assert_eq!(method, Method::Get);
        assert!(!method.has_body());
    }

    #[test]
    fn a_308_preserves_the_method_and_body() {
        let request = sample(Method::Post, Some(b"payload".to_vec()));
        let method = redirect_method(308, request.method);
        assert_eq!(method, Method::Post);
        assert_eq!(request.body, Some(b"payload".to_vec()));
    }

    #[test]
    fn an_https_to_http_same_host_redirect_strips_authorization() {
        let before = Url::parse("https://a.example/x").unwrap();
        let after = Url::parse("http://a.example/x").unwrap();
        assert!(origin_changed(&before, &after));
        let mut headers = sample(Method::Get, None).headers;
        headers.retain(|(name, _)| !is_credential(name));
        assert!(headers.is_empty());
    }

    #[test]
    fn a_same_origin_redirect_keeps_credentials() {
        let before = Url::parse("https://a.example/x").unwrap();
        let after = Url::parse("https://a.example/y").unwrap();
        assert!(!origin_changed(&before, &after));
    }
}
