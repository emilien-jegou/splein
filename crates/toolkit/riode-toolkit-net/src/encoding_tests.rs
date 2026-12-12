// Responsibility: What a content coding says, and that undoing it is bounded by the decoded size.

use super::*;

use std::io::Write;

use crate::header::pair;

fn headers(content_encoding: &str) -> Vec<(HeaderName, HeaderValue)> {
    vec![pair("content-encoding", content_encoding).expect("a literal header")]
}

#[cfg(feature = "net-compression")]
fn gzip(body: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body).expect("an in-memory write");
    encoder.finish().expect("an in-memory finish")
}

#[cfg(feature = "net-compression")]
fn zlib(body: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body).expect("an in-memory write");
    encoder.finish().expect("an in-memory finish")
}

#[cfg(feature = "net-compression")]
fn raw_deflate(body: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body).expect("an in-memory write");
    encoder.finish().expect("an in-memory finish")
}

/// A head with no `content-encoding` is a body already: the common case must cost nothing and must
/// not be interpreted as anything.
#[test]
fn the_absence_of_a_coding_is_no_work() {
    assert_eq!(Coding::of(&[]).expect("no header"), Coding::Identity);
    assert_eq!(
        decode(Coding::Identity, b"{\"ok\":true}".to_vec(), 1024).expect("identity"),
        b"{\"ok\":true}"
    );
}

/// The names a server actually sends, in the case it actually sends them.
#[test]
fn the_codings_a_server_names_are_the_two_this_client_decodes() {
    assert_eq!(
        Coding::of(&headers("gzip")).expect("gzip"),
        Coding::Gzip,
        "and `x-gzip`, the historical spelling, resolves to the same reader"
    );
    assert_eq!(Coding::of(&headers("x-gzip")).expect("x-gzip"), Coding::Gzip);
    assert_eq!(
        Coding::of(&headers("GZIP")).expect("gzip, in any case"),
        Coding::Gzip
    );
    assert_eq!(
        Coding::of(&headers("deflate")).expect("deflate"),
        Coding::Deflate
    );
}

/// An unknown coding is a refusal, not a body: handing back compressed bytes as text is how a shell
/// shows a gzip header in a label.
#[test]
fn an_unknown_coding_is_refused_by_name() {
    for unknown in ["compress", "zstd", "gzip, br"] {
        let error = Coding::of(&headers(unknown)).expect_err("not a coding this client knows");
        let message = error.to_string();
        assert!(
            message.contains(unknown),
            "the refusal names what arrived: {message}"
        );
    }
}

/// Brotli is refused with the reason, not with "unknown": the reader should learn that the client
/// chose not to, and why the header it advertises never says `br`.
#[test]
fn brotli_is_refused_and_the_refusal_says_why() {
    let error = Coding::of(&headers("br")).expect_err("no brotli decoder");
    let message = error.to_string();
    assert!(message.contains("brotli"), "{message}");
    assert!(
        !Coding::accepted().is_some_and(|accepted| accepted.contains("br")),
        "the advertisement must never claim a coding the refusal refuses"
    );
}

/// The round trip, for both codings, and for both readings of `deflate`.
#[cfg(feature = "net-compression")]
#[test]
fn every_coding_it_advertises_decodes_back_to_the_body() {
    let body = b"{\"name\":\"a shell\",\"ok\":true}".repeat(64);

    let decoded = decode(Coding::Gzip, gzip(&body), 1 << 20).expect("gzip decodes");
    assert_eq!(decoded, body);

    let decoded = decode(Coding::Deflate, zlib(&body), 1 << 20).expect("zlib decodes");
    assert_eq!(decoded, body, "the wrapped reading is tried first");

    let decoded = decode(Coding::Deflate, raw_deflate(&body), 1 << 20)
        .expect("a raw deflate body still decodes");
    assert_eq!(decoded, body, "the RFC 1951 reading is the fallback");
}

/// The cap is on the decoded size, which is the only size an attacker controls cheaply.
#[cfg(feature = "net-compression")]
#[test]
fn the_cap_is_on_the_decoded_bytes_not_the_compressed_ones() {
    // A megabyte of one repeated byte compresses to almost nothing: a cap on the compressed bytes
    // would admit this body, and it is exactly the body a cap exists to refuse.
    let bomb = vec![0u8; 1 << 20];
    let compressed = gzip(&bomb);
    assert!(
        (compressed.len() as u64) < 4096,
        "the fixture has to be small compressed for the test to mean anything"
    );

    let error = decode(Coding::Gzip, compressed, 4096).expect_err("the decoded body is over the cap");
    assert_eq!(error, NetError::BodyTooLarge { limit: 4096 });
}

/// With the feature off there is no decoder, so a compressed body is refused with the reason and a
/// different one from brotli's: this build *could* be rebuilt, brotli could not be made to fit.
#[cfg(not(feature = "net-compression"))]
#[test]
fn without_the_feature_a_compressed_body_names_the_feature() {
    let error = decode(Coding::Gzip, b"not really gzip".to_vec(), 1024)
        .expect_err("no decoder in this build");
    let message = error.to_string();
    assert!(message.contains("net-compression"), "{message}");
    assert_eq!(
        Coding::accepted(),
        None,
        "and the client does not advertise what it cannot read"
    );
}

/// The header and the decoder are one switch, so a client that can decode advertises exactly that —
/// and a caller who set their own keeps theirs.
#[cfg(feature = "net-compression")]
#[test]
fn the_client_advertises_the_codings_it_decodes_and_no_others() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use riode_core::reactive::ReactiveRuntime;
    use riode_toolkit_common::Runtime;

    use crate::client::use_http_client;
    use crate::url::Url;

    let runtime: Runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let http = use_http_client()
        .base_url(Url::parse("http://example.test").expect("a literal url"))
        .install(&runtime);

    let request = http.get("/x").build().expect("nothing to refuse");
    let advertised = request
        .headers
        .iter()
        .find(|(name, _)| name.is("accept-encoding"))
        .map(|(_, value)| value.as_str().to_string())
        .expect("a client that can decode gzip asks for it");
    assert_eq!(advertised, "gzip, deflate");
    assert!(!advertised.contains("br"), "and never one it refuses");

    // A caller's own header wins: theirs is the narrower promise, and the client must not widen it.
    let narrowed = http
        .get("/x")
        .header("accept-encoding", "identity")
        .build()
        .expect("nothing to refuse");
    let values: Vec<&str> = narrowed
        .headers
        .iter()
        .filter(|(name, _)| name.is("accept-encoding"))
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(values, vec!["identity"], "one header, the caller's");
}
