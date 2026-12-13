// Responsibility: The stdio transport — Content-Length framing in, one JSON document per message out.

mod complete;
mod diagnose;
mod document;
mod overlay;
mod scan;
mod server;
mod workspace;
mod tokens;
mod vocabulary;

use std::io::{self, BufRead, Read, Write};

use server::Server;

/// Runs the server over this process's standard input and output.
fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut server = Server::new();
    while let Some(body) = read_message(&mut input)? {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(&body) else {
            // A message this server cannot parse is one message, not a dead session: answer the error
            // the protocol asks for when an id is present, and keep reading.
            write_message(
                &mut output,
                r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}"#,
            )?;
            continue;
        };
        if let Some(reply) = server.handle(&message) {
            write_message(&mut output, &reply.to_string())?;
        }
        // Diagnostics are the server talking first: one `didChange` can produce a report the client
        // never asked for, and the queue is how that leaves without inventing a second return value.
        for notification in server.drain() {
            write_message(&mut output, &notification.to_string())?;
        }
    }
    Ok(())
}

/// The longest header line this transport reads.
///
/// The protocol's own headers are `Content-Length` and sometimes `Content-Type`: a kilobyte is two
/// orders of magnitude of headroom, and the limit exists so the length is this process's decision
/// rather than the peer's.
const MAX_HEADER: u64 = 1024;

/// Reads one message body, or `None` at end of input.
///
/// The framing is the protocol's: `Content-Length: <n>` among header lines, a blank line, then `n`
/// bytes. Unknown headers are read and ignored — `Content-Type` is the only other one a client sends,
/// and a client is free to add more.
fn read_message(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut length: Option<usize> = None;
    loop {
        let mut line = String::new();
        // Bounded: a header line is a few dozen bytes, and a peer that never sends a newline would
        // otherwise decide how much this process allocates.
        if Read::take(&mut *input, MAX_HEADER).read_line(&mut line)? == 0 { // riode-lint: allow(unbounded-read): bounded by MAX_HEADER — one header line cannot outgrow a kilobyte
            return Ok(None);
        }
        if !line.ends_with('\n') {
            return Err(io::Error::other("a header line without a newline, past the header limit"));
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            length = value.trim().parse().ok();
        }
    }
    let Some(length) = length else {
        return Err(io::Error::other("a message without a Content-Length header"));
    };
    let mut body = vec![0u8; length];
    input.read_exact(&mut body)?;
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

/// Writes one message body with its framing.
fn write_message(output: &mut impl Write, body: &str) -> io::Result<()> {
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod transport_tests;
