// Responsibility: The path-data lexer — whitespace, command letters, and
// SVG number scanning.

use super::parse::PathError;

pub(super) struct Lexer<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) pos: usize,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    pub(super) fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    pub(super) fn command(&mut self) -> Option<(char, bool, usize)> {
        let c = self.peek()? as char;
        if c.is_ascii_alphabetic() {
            self.pos += 1;
            Some((c.to_ascii_uppercase(), c.is_ascii_uppercase(), self.pos))
        } else {
            None
        }
    }

    /// One SVG number: sign, digits, optional fraction and exponent.
    /// A sign change is a separator per the grammar, so a `-` peeked here
    /// only counts when it starts a number, which the number grammar
    /// itself handles.
    pub(super) fn number(&mut self) -> Result<f32, PathError> {
        self.skip_ws();
        let start = self.pos;
        let b = self.bytes;
        if self.pos < b.len() && (b[self.pos] == b'+' || b[self.pos] == b'-') {
            self.pos += 1;
        }
        let mut int_digits = 0;
        while self.pos < b.len() && b[self.pos].is_ascii_digit() {
            self.pos += 1;
            int_digits += 1;
        }
        if self.pos < b.len() && b[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < b.len() && b[self.pos].is_ascii_digit() {
                self.pos += 1;
                int_digits += 1;
            }
        }
        if int_digits == 0 {
            return Err(PathError {
                at: start,
                message: "expected a number".to_string(),
            });
        }
        if self.pos < b.len() && (b[self.pos] == b'e' || b[self.pos] == b'E') {
            let save = self.pos;
            self.pos += 1;
            if self.pos < b.len() && (b[self.pos] == b'+' || b[self.pos] == b'-') {
                self.pos += 1;
            }
            if self.pos < b.len() && b[self.pos].is_ascii_digit() {
                while self.pos < b.len() && b[self.pos].is_ascii_digit() {
                    self.pos += 1;
                }
            } else {
                // Not an exponent after all; rewind.
                self.pos = save;
            }
        }
        let text = std::str::from_utf8(&b[start..self.pos]).unwrap_or_default();
        text.parse::<f32>().map_err(|_| PathError {
            at: start,
            message: format!("`{text}` is not a finite number"),
        })
    }

    /// One SVG arc flag: a single `0` or `1`, which the grammar allows to run straight into the next
    /// number (`a5 5 0 015 5`). Read as a flag and not as a number for that reason — the number
    /// scanner would swallow `01` as one.
    pub(super) fn flag(&mut self) -> Result<bool, PathError> {
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
            self.pos += 1;
            self.skip_ws();
        }
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            _ => Err(PathError {
                at: self.pos,
                message: "expected an arc flag (0 or 1)".to_string(),
            }),
        }
    }

    /// Skips one SVG separator (space, comma).
    pub(super) fn sep(&mut self) {
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
            self.pos += 1;
        }
    }
}
