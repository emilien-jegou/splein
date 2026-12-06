// Responsibility: The one door for text whose size a peer chose.

use std::io::{self, BufRead, Read};

/// What a peer is allowed to cost us, in the three dimensions that matter.
///
/// One struct rather than three parameters because every reader in the family
/// takes all three: a hook that bound its bytes but not its record count was
/// bounded in name only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadLimits {
    /// The largest single record — one line, one frame.
    pub max_record: u64,
    /// The largest whole payload: a file, a body.
    pub max_total: u64,
    /// How many records a feed keeps. Older ones are dropped.
    pub max_records: usize,
}

impl Default for ReadLimits {
    fn default() -> Self {
        Self {
            max_record: 64 * 1024,
            max_total: 8 * 1024 * 1024,
            max_records: 256,
        }
    }
}

/// One record a peer sent, already at or under `max_record`.
///
/// Opaque on purpose. The reader is where the bound is enforced, so a `String`
/// that came off a socket should not exist before that enforcement — a caller
/// holding a `Record` is holding the proof that the size was checked, and there
/// is no `&mut String` to grow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record(String);

impl Record {
    /// The record's text, without its line terminator.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The record's text, owned — for a signal or a message that must outlive it.
    pub fn into_string(self) -> String {
        self.0
    }
}

/// Why a read from a peer stopped.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The peer sent a record longer than the limit, or stopped mid-record.
    #[error("record over the {limit}-byte limit")]
    Overrun {
        /// The cap that was hit.
        limit: u64,
    },
    /// The peer sent something that is not text.
    #[error("peer sent invalid utf-8")]
    NotUtf8,
    /// The stream itself failed.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Reads one line-terminated record, refusing one past the limit *before* it is
/// held whole.
///
/// A bare EOF is [`io::ErrorKind::UnexpectedEof`]: every caller in this family
/// uses it as "the connection ended", which is not an error worth a message of
/// its own but must not be mistaken for a record.
pub fn read_record(reader: &mut impl BufRead, limits: ReadLimits) -> Result<Record, ReadError> {
    let max_record = limits.max_record;
    let mut bytes = Vec::new();
    // The terminator is not part of the record, so it is not part of the budget:
    // two bytes of slack let a record that fills the cap exactly still be legal,
    // and the overrun is proved by the *content* being longer than the cap.
    reader
        .by_ref()
        .take(max_record + 2)
        .read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() {
        return Err(ReadError::Io(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the peer closed",
        )));
    }
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    if bytes.len() as u64 > max_record {
        // The rest of the over-long record is swallowed here, not left in the
        // stream: its tail would otherwise come back as records of its own, and
        // one huge line would land as a dozen plausible-looking fragments.
        skip_record(reader)?;
        return Err(ReadError::Overrun { limit: max_record });
    }
    String::from_utf8(bytes)
        .map(Record)
        .map_err(|_| ReadError::NotUtf8)
}

/// Discards up to the next terminator, a chunk at a time — the sink never holds
/// more than one chunk, so skipping a record is as bounded as reading one.
fn skip_record(reader: &mut impl BufRead) -> io::Result<()> {
    let mut sink = Vec::new();
    loop {
        sink.clear();
        let read = reader.by_ref().take(8 * 1024).read_until(b'\n', &mut sink)?;
        if read == 0 || sink.last() == Some(&b'\n') {
            return Ok(());
        }
    }
}

/// Reads a whole payload through the cap: a file, a config, an image URL body.
///
/// `max_total` is checked by reading one byte past it, so "exactly at the limit"
/// succeeds and "one over" fails — a cap that a full-size value cannot meet is a
/// cap that lies about what it allows.
pub fn read_capped_to_string(reader: impl Read, limits: ReadLimits) -> Result<String, ReadError> {
    let mut bytes = Vec::new();
    reader
        .take(limits.max_total + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.max_total {
        return Err(ReadError::Overrun {
            limit: limits.max_total,
        });
    }
    String::from_utf8(bytes).map_err(|_| ReadError::NotUtf8)
}

/// Appends to a feed, dropping the oldest records past `limits.max_records`.
///
/// The cap is the contract for every feed in the family, so no caller states it
/// twice: a hook with its own magic number is a hook whose number will drift.
pub fn push_capped<T>(feed: &mut Vec<T>, item: T, limits: ReadLimits) {
    feed.push(item);
    let excess = feed.len().saturating_sub(limits.max_records);
    if excess > 0 {
        feed.drain(..excess);
    }
}

/// A window of records that cannot grow past its limit.
///
/// [`push_capped`] is a call a caller has to remember; this is a *value* whose
/// only door is that call. A reactive feed typed `Signal<Feed<T>>` therefore
/// cannot hold an unbounded history — the cap is in the type, not in the one
/// call site that happened to remember it, and a second collection added later
/// inherits the bound instead of the bug.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feed<T> {
    items: Vec<T>,
    limits: ReadLimits,
}

impl<T> Feed<T> {
    /// An empty window under `limits`.
    pub fn with_limits(limits: ReadLimits) -> Self {
        Self {
            items: Vec::new(),
            limits,
        }
    }

    /// Adds one record, dropping the oldest past the limit.
    pub fn push(&mut self, item: T) {
        push_capped(&mut self.items, item, self.limits);
    }

    /// Drops the records `keep` refuses.
    ///
    /// Removing can never break the bound, so this is the one mutation a caller
    /// gets beyond [`Feed::push`]: a model that evicts by identity still cannot
    /// grow past its window.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.items.retain(|item| keep(item));
    }

    /// The records still in the window, oldest first.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// The records still in the window, oldest first, as an iterator.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    /// The newest record, when the window holds one.
    pub fn last(&self) -> Option<&T> {
        self.items.last()
    }

    /// How many records the window holds.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the window is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<T> Default for Feed<T> {
    fn default() -> Self {
        Self::with_limits(ReadLimits::default())
    }
}

impl<'a, T> IntoIterator for &'a Feed<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

#[cfg(test)]
#[path = "bounded_tests.rs"]
mod tests;
