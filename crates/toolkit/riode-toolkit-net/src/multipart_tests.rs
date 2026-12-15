// Responsibility: That the multipart body and the header announcing it cannot disagree, and that a
// field name cannot write headers.

use super::*;

/// The body and the header are produced together, because the boundary lives in one and delimits the
/// other: a caller who set them separately would send bytes no server can split.
#[test]
fn the_boundary_in_the_header_is_the_boundary_in_the_body() {
    let (body, content_type) = Multipart::new()
        .text("title", "a shell")
        .file("avatar", "me.png", b"\x89PNG".to_vec())
        .encode()
        .expect("nothing to refuse");

    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .expect("the content type announces the boundary");
    let text = String::from_utf8_lossy(&body);

    assert_eq!(
        text.matches(&format!("--{boundary}\r\n")).count(),
        2,
        "one delimiter per part, and the closing one is spelled differently"
    );
    assert!(text.ends_with(&format!("--{boundary}--\r\n")));
    assert!(text.contains("content-disposition: form-data; name=\"title\"\r\n\r\na shell"));
    assert!(text.contains("name=\"avatar\"; filename=\"me.png\""));
    assert!(text.contains("content-type: application/octet-stream"));
}

/// A quote or a newline in a field name would end the quoted parameter early — the same injection a
/// header value refuses, one level down.
#[test]
fn a_field_name_that_would_break_its_parameter_is_refused() {
    for bad in [
        "a\"b",
        "a\r\ncontent-type: text/html",
        "line\nbreak",
        "nul\0",
    ] {
        let error = Multipart::new()
            .text(bad, "value")
            .encode()
            .expect_err("this name cannot be written into a quoted parameter");
        assert!(
            matches!(error, NetError::Header(_)),
            "the refusal belongs to the header grammar: {error:?}"
        );
    }
    let error = Multipart::new()
        .file("ok", "bad\"name.png", b"x".to_vec())
        .encode()
        .expect_err("a filename is written into the same grammar");
    assert!(matches!(error, NetError::Header(_)), "{error:?}");
}

/// An empty name is not a field: it would produce `name=""`, which no server can bind to anything.
#[test]
fn an_empty_field_name_is_refused() {
    let error = Multipart::new()
        .text("", "value")
        .encode()
        .expect_err("a field with no name is not a field");
    assert!(error.to_string().contains("empty"), "{error}");
}

/// Two bodies built in the same process must not share a boundary, or a server that keeps one of
/// them can be confused by the other.
#[test]
fn two_bodies_never_share_a_boundary() {
    let first = Multipart::new().encode().expect("empty is legal").1;
    let second = Multipart::new().encode().expect("empty is legal").1;
    assert_ne!(first, second);
}

/// A request that carries a multipart body carries the header that announces it, with no second call
/// from the caller — and a refused field is reported by the one step that builds the request.
#[test]
fn the_request_gains_the_content_type_and_reports_a_refused_field() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use riode_core::reactive::ReactiveRuntime;
    use riode_toolkit_common::Runtime;

    use crate::client::use_http_client;
    use crate::url::Url;

    // `install`, not `call`: the ambient door needs a component body, and the point of this test is
    // what `build` produces, which needs no body at all.
    let runtime: Runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let http = use_http_client()
        .base_url(Url::parse("http://example.test").expect("a literal url"))
        .install(&runtime);

    let built = http
        .post("/upload")
        .multipart(Multipart::new().text("title", "a shell"))
        .build()
        .expect("nothing to refuse");
    let content_type = built
        .headers
        .iter()
        .find(|(name, _)| name.is("content-type"))
        .map(|(_, value)| value.as_str().to_string())
        .expect("the boundary has to reach the head");
    assert!(content_type.starts_with("multipart/form-data; boundary="));

    let refused = http
        .post("/upload")
        .multipart(Multipart::new().text("bad\"name", "value"))
        .build()
        .expect_err("the field name cannot be written");
    assert!(matches!(refused, NetError::Header(_)), "{refused:?}");
}
