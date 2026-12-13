// Responsibility: The open buffers, and the line/character to byte-offset conversion an editor's positions need.

use std::collections::HashMap;

/// One open document.
pub(crate) struct Document {
    text: String,
}

impl Document {
    /// A document holding `text`.
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// The whole text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the whole text, which is what a full-sync change is.
    pub(crate) fn replace(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }

    /// The byte offset an editor's `(line, character)` position names.
    ///
    /// `character` counts **UTF-16 code units**, not bytes and not characters — that is what the
    /// Language Server Protocol says, and a server that counted bytes would put the cursor one place
    /// per `é` and two per emoji away from where the user sees it. A position past the end of a line
    /// clamps to the end of it, because a completion request always arrives at a position the client
    /// believes exists and refusing it would show no menu at all.
    pub(crate) fn offset_at(&self, line: u32, character: u32) -> usize {
        let mut offset = 0;
        for (index, current) in self.text.split_inclusive('\n').enumerate() {
            if usize::try_from(line).ok() == Some(index) {
                // Counted in `usize` and compared against a widened `character`: the protocol's
                // position is a `u32`, and narrowing either side would be a cast this file cannot
                // justify. A `u32` is never wider than a `usize` on a target this server builds for.
                let character = usize::try_from(character).unwrap_or(usize::MAX);
                let mut units = 0usize;
                for (byte, ch) in current.char_indices() {
                    if units >= character {
                        return offset + byte;
                    }
                    units += ch.len_utf16();
                }
                // Past the last character: the end of the line, before its newline.
                return offset + current.trim_end_matches('\n').len();
            }
            offset += current.len();
        }
        self.text.len()
    }

    /// The editor position a byte offset names, counted the way `offset_at` reads them.
    ///
    /// The inverse of [`Document::offset_at`], and it has to agree with it exactly: a diagnostic whose
    /// range is computed in bytes and reported in characters underlines the wrong word, which is worse
    /// than no diagnostic at all.
    pub(crate) fn position_at(&self, offset: usize) -> (u32, u32) {
        let offset = offset.min(self.text.len());
        let mut line = 0u32;
        let mut line_start = 0usize;
        for (byte, ch) in self.text.char_indices() {
            if byte >= offset {
                break;
            }
            if ch == '\n' {
                line += 1;
                line_start = byte + 1;
            }
        }
        let character = self.text[line_start..offset].chars().map(char::len_utf16).sum::<usize>();
        (line, u32::try_from(character).unwrap_or(u32::MAX))
    }
}

/// Every document the client has opened, keyed by its URI.
#[derive(Default)]
pub(crate) struct Documents {
    documents: HashMap<String, Document>,
}

impl Documents {
    /// Stores a document, replacing an earlier copy of the same URI.
    pub(crate) fn open(&mut self, uri: &str, text: impl Into<String>) {
        self.documents.insert(uri.to_string(), Document::new(text));
    }

    /// Replaces a document's text, ignoring a change to a document nobody opened.
    pub(crate) fn replace(&mut self, uri: &str, text: impl Into<String>) {
        if let Some(document) = self.documents.get_mut(uri) {
            document.replace(text);
        }
    }

    /// Closes a document.
    pub(crate) fn close(&mut self, uri: &str) {
        self.documents.remove(uri);
    }

    /// The document at `uri`.
    pub(crate) fn get(&self, uri: &str) -> Option<&Document> {
        self.documents.get(uri)
    }
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod document_tests;
