// Responsibility: A `multipart/form-data` body — parts in, one encoded body and its content type out.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{NetError, NetResult};

/// The counter half of a boundary.
///
/// A boundary has to be a string no part can contain, and the only honest way to get one without a
/// random number generator is to make it unlikely by construction: a fresh counter value and the
/// process's own clock, which no caller writes into a field.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The longest boundary RFC 2046 allows.
const MAX_BOUNDARY: usize = 70;

/// A `multipart/form-data` body under construction.
///
/// The builder never returns `Result`: a field name or filename the grammar refuses is *remembered*
/// and reported by the one call that has to fail — the same shape as [`Request::json`], where a
/// value that does not serialise is kept as an error rather than breaking the chain. A chain that
/// returns `Result` from every step is unusable, and the refusal still has to arrive somewhere
/// before a socket exists.
///
/// [`Request::json`]: crate::Request::json
pub struct Multipart {
    boundary: String,
    parts: Vec<Part>,
    error: Option<NetError>,
}

/// One field of a multipart body.
struct Part {
    name: String,
    filename: Option<String>,
    content_type: Option<String>,
    body: Vec<u8>,
}

impl Default for Multipart {
    fn default() -> Self {
        Self::new()
    }
}

#[bon::bon]
impl Multipart {
    /// An empty body with its own boundary.
    pub fn new() -> Self {
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        // Process start is monotonic and unique per process; the serial keeps two bodies built in
        // the same nanosecond apart. Both are hex, so the boundary survives any transport.
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
            .unwrap_or(0);
        let boundary = format!("riode-{since:016x}-{serial:08x}");
        debug_assert!(boundary.len() <= MAX_BOUNDARY);
        Self {
            boundary,
            parts: Vec::new(),
            error: None,
        }
    }

    /// Adds a plain field.
    pub fn text(mut self, name: &str, value: impl Into<String>) -> Self {
        let name = match field_name(name) {
            Ok(name) => name,
            Err(error) => {
                self.error = self.error.or(Some(error));
                return self;
            }
        };
        self.parts.push(Part {
            name,
            filename: None,
            content_type: None,
            body: value.into().into_bytes(),
        });
        self
    }

    /// Adds a file field.
    ///
    /// The filename is checked the same way a field name is: it lands inside a quoted parameter in
    /// a header, and a quote or a newline in it would end the parameter early and let the caller
    /// write headers.
    pub fn file(self, name: &str, filename: &str, body: impl Into<Vec<u8>>) -> Self {
        self.file_as()
            .name(name)
            .filename(filename)
            .content_type("application/octet-stream")
            .body(body)
            .call()
    }

    /// Adds a file field with an explicit part content type.
    #[builder]
    pub fn file_as(
        mut self,
        name: &str,
        filename: &str,
        content_type: &str,
        body: impl Into<Vec<u8>>,
    ) -> Self {
        let parsed = field_name(name).and_then(|name| {
            let filename = field_name(filename)?;
            Ok((name, filename))
        });
        let (name, filename) = match parsed {
            Ok(pair) => pair,
            Err(error) => {
                self.error = self.error.or(Some(error));
                return self;
            }
        };
        self.parts.push(Part {
            name,
            filename: Some(filename),
            content_type: Some(content_type.to_string()),
            body: body.into(),
        });
        self
    }

    /// The encoded body and the `content-type` that announces it.
    ///
    /// Both are needed together — the boundary lives in the header and delimits the body — so they
    /// are returned together rather than as two calls that can disagree.
    pub fn encode(self) -> NetResult<(Vec<u8>, String)> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let mut body = Vec::new();
        for part in &self.parts {
            body.extend_from_slice(format!("--{}\r\n", self.boundary).as_bytes());
            body.extend_from_slice(b"content-disposition: form-data; name=\"");
            body.extend_from_slice(part.name.as_bytes());
            body.push(b'"');
            if let Some(filename) = &part.filename {
                body.extend_from_slice(b"; filename=\"");
                body.extend_from_slice(filename.as_bytes());
                body.push(b'"');
            }
            body.extend_from_slice(b"\r\n");
            if let Some(content_type) = &part.content_type {
                body.extend_from_slice(format!("content-type: {content_type}\r\n").as_bytes());
            }
            body.extend_from_slice(b"\r\n");
            body.extend_from_slice(&part.body);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        Ok((
            body,
            format!("multipart/form-data; boundary={}", self.boundary),
        ))
    }
}

/// A field name or filename that cannot break the part it is written into.
///
/// The rule is the header grammar's: printable ASCII minus the quote, so the quoted parameter
/// cannot be closed early, and no control byte, so no line can be terminated early either.
fn field_name(value: &str) -> NetResult<String> {
    if value.is_empty() {
        return Err(NetError::Header(
            "a multipart field name or filename cannot be empty".to_string(),
        ));
    }
    if let Some(byte) = value
        .bytes()
        .find(|byte| *byte < 0x20 || *byte == 0x7f || *byte == b'"')
    {
        return Err(NetError::Header(format!(
            "multipart field name or filename `{value}` holds {byte:#04x}, which would break the \
             quoted parameter it is written into"
        )));
    }
    Ok(value.to_string())
}

#[cfg(test)]
#[path = "multipart_tests.rs"]
mod tests;
