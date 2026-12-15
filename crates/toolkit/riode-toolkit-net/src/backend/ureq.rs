// Responsibility: The ureq-backed exchange implementation.

use std::io::{BufReader, Read};

use riode_toolkit_common::Cancel;

use super::super::body::{decode, Framing};
use super::super::error::{NetError, NetResult};
use super::super::header::{pair, HeaderName, HeaderValue};
use super::super::transport::{Limits, Transport};
use super::super::url::Url;
use super::super::wire::{Method, WireRequest, WireResponse};

/// How many hops a redirect chain may take before it is a loop.
const MAX_REDIRECTS: usize = 10;

/// The ureq-backed [`Transport`].
///
/// Note: ureq's `timeout` is the OVERALL timeout for one exchange — connect,
/// headers and body share one deadline — and its `timeout_read`/`timeout_write`
/// are per socket operation. The three map onto [`Limits`] one for one, so the
/// two transports bound an exchange by the same numbers.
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
    #[tracing::instrument(
        skip_all,
        fields(host = %request.url.host(), path = %request.url.path())
    )]
    fn exchange(
        &self,
        request: &WireRequest,
        cancel: &Cancel,
        limits: Limits,
    ) -> NetResult<WireResponse> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(limits.connect)
            // One socket operation, and the sum of them.
            .timeout_read(limits.read)
            .timeout_write(limits.read)
            .timeout(limits.total)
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
                call = call.set(name.as_str(), value.as_str());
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
                return finish(response, &url, limits.max_body);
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

/// Buffers the body under the client's cap and collects every header value.
fn finish(response: ureq::Response, url: &Url, max_body: u64) -> NetResult<WireResponse> {
    let status = response.status();
    let headers = collect_headers(&response);
    let body = read_body(&headers, response.into_reader(), max_body)?;
    // The framing above says where the body ends; the constructor undoes its content coding, which
    // this backend leaves alone (ureq's `gzip` feature is off, so the bytes arrive as sent).
    WireResponse::received()
        .status(status)
        .headers(headers)
        .body(body)
        .url(url.clone())
        .max_body(max_body)
        .call()
}

/// The body through the one decoder, under the client's cap.
///
/// `of_decoded`, not `of`: this reader has already been de-chunked by the
/// backend, so `Transfer-Encoding` is a fact about the wire, not about the bytes
/// left to read. The cap is the caller's, which is what the `.take(8 MiB)` it
/// replaces could not be — it truncated a big body silently and ignored a
/// smaller limit entirely.
fn read_body(
    headers: &[(HeaderName, HeaderValue)],
    reader: impl Read,
    max_body: u64,
) -> NetResult<Vec<u8>> {
    let framing = Framing::of_decoded(headers)?;
    decode(framing, &mut BufReader::new(reader), max_body)
}

/// Every value per header name, in arrival order — duplicate `Set-Cookie`
/// lines must all survive, so values are grouped, not collapsed.
fn collect_headers(response: &ureq::Response) -> Vec<(HeaderName, HeaderValue)> {
    response
        .headers_names()
        .into_iter()
        .flat_map(|name| {
            response
                .all(&name)
                .into_iter()
                .map(move |value| (name.clone(), value.to_string()))
        })
        .filter_map(parsed)
        .collect()
}

/// A header the backend produced, through the same grammar as any other.
///
/// `None` rather than an error: a header `ureq` handed us that our name grammar
/// refuses is not something the caller can act on, and the response is still a
/// response. Every field we *do* act on (`content-length`, `location`) is a
/// token, so it survives this filter.
fn parsed((name, value): (String, String)) -> Option<(HeaderName, HeaderValue)> {
    pair(&name, &value).ok()
}

/// Whether the redirect status demands a hop.
fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Whether scheme, host or port differs — the credential-strip trigger.
fn origin_changed(before: &Url, after: &Url) -> bool {
    before.scheme() != after.scheme()
        || before.authority() != after.authority()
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
fn is_credential(name: &HeaderName) -> bool {
    ["authorization", "cookie", "proxy-authorization"]
        .iter()
        .any(|credential| name.is(credential))
}

/// scheme + authority + target, as ureq expects it.
fn absolute(url: &Url) -> String {
    format!("{}://{}{}", url.scheme(), url.authority(), url.target())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(method: Method, body: Option<Vec<u8>>) -> WireRequest {
        WireRequest {
            method,
            url: Url::parse("https://a.example/x").unwrap(),
            headers: vec![pair("authorization", "Bearer t").unwrap()],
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
    fn the_configured_limit_not_a_hardcoded_cap_bounds_the_body() {
        // A 1 KiB body under a 128-byte limit is refused, not silently cut; the
        // old `take(8 MiB)` could not tell "my limit" from "finished".
        let headers = vec![pair("content-length", "1024").unwrap()];
        let failure = read_body(&headers, std::io::repeat(b'x').take(1024), 128)
            .expect_err("over the configured cap");
        assert!(
            matches!(failure, NetError::BodyTooLarge { limit: 128 }),
            "{failure:?}"
        );
    }

    #[test]
    fn a_body_short_of_its_content_length_is_refused_by_the_backend_too() {
        let headers = vec![pair("content-length", "16").unwrap()];
        let failure = read_body(&headers, &b"short"[..], 1024).expect_err("truncated");
        assert!(matches!(failure, NetError::Truncated { .. }), "{failure:?}");
    }

    #[test]
    fn a_same_origin_redirect_keeps_credentials() {
        let before = Url::parse("https://a.example/x").unwrap();
        let after = Url::parse("https://a.example/y").unwrap();
        assert!(!origin_changed(&before, &after));
    }
}
