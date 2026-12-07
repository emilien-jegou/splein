// Responsibility: What one pam_conv callback may allocate, and the block it hands back.

use crate::pam_child::PamResponseStr;
use crate::secret::Secret;

/// The most messages one PAM conversation may present at once.
///
/// A module picks `msg_count`, and every entry costs a `PamResponseStr` plus the
/// string libpam later frees. `memset`-based conversations in the wild use one or
/// two; 64 is far past any honest stack and small enough that a bogus count is a
/// refusal rather than an allocation.
pub(crate) const MAX_PAM_MESSAGES: libc::c_int = 64;

/// Whether a count is one this helper will answer.
///
/// The pure half of the check, so a test can ask what the `extern "C"` callback
/// cannot: the callback needs libpam-owned pointers to run at all.
pub(crate) fn accepts(msg_count: libc::c_int) -> bool {
    (1..=MAX_PAM_MESSAGES).contains(&msg_count)
}

/// The reply block: the array libpam reads, and the count that sized it.
///
/// One value owning both means the ceiling is checked once, where the memory is
/// allocated, rather than in the callback beside the arithmetic — and the block
/// cannot outlive its count or be handed over twice.
pub(crate) struct Replies {
    block: *mut PamResponseStr,
    count: libc::c_int,
}

impl Replies {
    /// Allocates a zeroed block for `count` replies.
    ///
    /// `None` for a count outside [`accepts`], and for a `calloc` that failed;
    /// both are `PAM_CONV_ERR` to the caller. `calloc` cannot overflow: it fails
    /// instead of wrapping, so the multiplication is safe by the same door.
    pub(crate) fn new(count: libc::c_int) -> Option<Self> {
        if !accepts(count) {
            return None;
        }
        // SAFETY: libpam frees the array (with each entry's `resp` string, per
        // its contract); calloc zeroes the retcode fields we never touch.
        let block = unsafe {
            libc::calloc(
                usize::try_from(count).unwrap_or(0),
                size_of::<PamResponseStr>(),
            )
            .cast::<PamResponseStr>()
        };
        if block.is_null() {
            return None;
        }
        Some(Self { block, count })
    }

    /// Records the answer to message `index`.
    ///
    /// Out of range is a no-op rather than a write: the index comes from the loop
    /// over `count`, so this is the backstop that keeps a slip a bug instead of
    /// memory corruption.
    pub(crate) fn answer(&mut self, index: libc::c_int, response: &Secret) {
        if index < 0 || index >= self.count {
            return;
        }
        // No fallback left to take: the answer is NUL-free by construction, so this is a clone of
        // an already-validated C string rather than a conversion that can fail.
        let answer = response.to_c_string().into_raw();
        // SAFETY: entry `index` of our own block; libpam owns (and frees) the
        // array and each `resp` string.
        #[allow(clippy::multiple_unsafe_ops_per_block)]
        unsafe {
            (*self.block.offset(index as isize)).resp = answer;
            (*self.block.offset(index as isize)).resp_retcode = 0;
        }
    }

    /// Hands the block to libpam, which owns it from here.
    pub(crate) fn release(self) -> *mut PamResponseStr {
        self.block
    }
}

#[cfg(test)]
mod tests {
    use super::{accepts, Replies, MAX_PAM_MESSAGES};

    #[test]
    fn a_refused_message_count_is_not_allocated() {
        // The ceiling is a predicate, so it can be asked directly — the callback
        // itself needs libpam-owned pointers and cannot be unit-tested.
        assert!(accepts(1));
        assert!(accepts(MAX_PAM_MESSAGES));
        assert!(!accepts(0), "no messages is not a conversation");
        assert!(!accepts(-1));
        assert!(!accepts(MAX_PAM_MESSAGES + 1));
        assert!(!accepts(libc::c_int::MAX), "the count is the door");
        assert!(Replies::new(MAX_PAM_MESSAGES + 1).is_none());
        assert!(Replies::new(0).is_none());
    }

    #[test]
    fn an_accepted_count_allocates_only_that_block() {
        let replies = Replies::new(2).expect("two replies");
        // Freeing the block ourselves is what libpam would do.
        // SAFETY: our own calloc'd block, not yet handed over.
        unsafe { libc::free(replies.release() as *mut libc::c_void) };
    }
}
