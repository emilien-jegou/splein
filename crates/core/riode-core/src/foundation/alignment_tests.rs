// Responsibility: Proof that `wrap=`'s two words are the whole vocabulary at both doors — the
// compile-time table and the run-time reader — and that the retired spellings are gone from both.

use super::Wrap;
use std::str::FromStr;

/// The words `view!` accepts, which are the words Rust accepts.
///
/// `views` lowers `wrap="auto"` through the same table this reads, so a word the attribute takes and
/// the run-time door refuses would be two vocabularies for one prop. Case and padding are the
/// reader's tolerance, not a second spelling.
#[test]
fn the_two_words_are_the_whole_vocabulary() {
    assert_eq!(Wrap::from_str("auto"), Ok(Wrap::Auto));
    assert_eq!(Wrap::from_str("none"), Ok(Wrap::None));
    assert_eq!(Wrap::from_str(" Auto "), Ok(Wrap::Auto));
}

/// The spellings that were retired are gone at both doors.
///
/// A view that says `nowrap` does not compile any more, so a run-time reader that still understood it
/// would be the one place the old vocabulary kept working — and the place a stored preference would
/// quietly keep it alive. `balanced` is refused rather than accepted-and-ignored: it names one
/// non-greedy algorithm that has no implementation yet.
#[test]
fn the_retired_spellings_are_refused() {
    for retired in ["wrap", "nowrap", "no", "balanced"] {
        let error = Wrap::from_str(retired).expect_err("a retired spelling is refused");
        assert!(error.contains("`auto`"), "{retired}: {error}");
        // The run-time door answers the default and says so once, rather than panicking.
        assert_eq!(Wrap::from(retired), Wrap::None, "{retired}");
    }
}
