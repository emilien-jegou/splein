// Responsibility: The answer a PAM conversation may carry — a string that cannot hold a NUL, and
// that no log prints.

//! libpam reads an answer as a C string, so the wire format's `String` and the FFI's `CString` are
//! two views of one value that can disagree: `CString::new` refuses an interior NUL, and the old
//! conversion answered that refusal with `unwrap_or_default()` — a NUL-bearing password reached
//! PAM as the empty string, which is a *real answer* and not an error. At best that is a guaranteed
//! `AuthFailed` an operator debugs as "wrong password"; at worst it is a confused deputy.
//!
//! `Secret` is that pair made one value: validated once at construction, both views built from the
//! same checked bytes, so neither the FFI call nor the socket write has a fallback left to take.
//! It is also the only place in the crate that knows an answer is a secret, which is why its
//! `Debug` is redacted — `PamResponse` derives `Debug` and used to print passwords.

use std::ffi::CString;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// What a secret can fail to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SecretError {
    /// The answer carried a NUL byte, which a C string cannot represent.
    #[error("a secret cannot contain a NUL byte")]
    InteriorNul,
}

/// An answer a conversation may carry: NUL-free, and never printed.
///
/// Constructed only through [`Secret::new`], and deserialized only through the same check, so a
/// NUL-bearing answer is refused at both doors it could enter by — the app's [`respond`] and the
/// helper's frame read.
///
/// [`respond`]: crate::Prompt::respond
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret {
    /// The answer as the app wrote it.
    text: String,
    /// The same bytes as libpam reads them. Built from `text` in one place, so the two cannot
    /// disagree about the answer.
    c: CString,
}

impl Secret {
    /// Checks an answer, refusing the one byte a C string cannot carry.
    pub fn new(value: impl Into<String>) -> Result<Self, SecretError> {
        let text = value.into();
        let c = CString::new(text.as_str()).map_err(|_| SecretError::InteriorNul)?;
        Ok(Self { text, c })
    }

    /// The answer as text — for a comparison, a length, a re-prompt guard.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the answer is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The answer as libpam reads it. A clone, because the reply block takes ownership.
    #[must_use]
    pub(crate) fn to_c_string(&self) -> CString {
        self.c.clone()
    }
}

impl fmt::Debug for Secret {
    /// Redacted: a secret prints as a secret. The old answer string was a `String` field on a
    /// `Debug`-deriving struct, so any `{:?}` on a conversation event printed the password.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl std::str::FromStr for Secret {
    type Err = SecretError;

    fn from_str(value: &str) -> Result<Self, SecretError> {
        Self::new(value)
    }
}

impl TryFrom<String> for Secret {
    type Error = SecretError;

    fn try_from(value: String) -> Result<Self, SecretError> {
        Self::new(value)
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de> Deserialize<'de> for Secret {
    /// A frame carrying a NUL is a bad frame, not an empty answer: refusing it here is what keeps
    /// the helper from answering a prompt with something the app never said.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::{Secret, SecretError};

    #[test]
    fn a_nul_is_refused_at_construction() {
        assert_eq!(Secret::new("a\0b"), Err(SecretError::InteriorNul));
        assert!(Secret::new("hunter2").is_ok());
        assert!(
            Secret::new(String::new()).is_ok(),
            "an empty answer is a valid answer"
        );
    }

    #[test]
    fn the_two_views_of_one_secret_agree() {
        let secret = Secret::new("hunter2").expect("no NUL");
        assert_eq!(secret.as_str(), "hunter2");
        assert_eq!(secret.to_c_string().to_bytes(), b"hunter2");
    }

    #[test]
    fn a_secret_does_not_print_itself() {
        let secret = Secret::new("hunter2").expect("no NUL");
        let printed = format!("{secret:?}");
        assert!(!printed.contains("hunter2"), "printed: {printed}");
    }

    #[test]
    fn a_frame_carrying_a_nul_is_refused_rather_than_silently_emptied() {
        let decoded: Result<crate::wire::PamResponse, _> =
            serde_json::from_str(r#"{"response":"a\u0000b"}"#);
        assert!(decoded.is_err(), "a NUL in a frame is a bad frame");
    }
}
