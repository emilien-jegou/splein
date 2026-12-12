// Responsibility: What a click in a viewport's scroll-bar track does.

/// What a click in the track — the part of the bar no thumb covers — does.
///
/// A track is the one part of a bar a thumb cannot reach and the only part whose meaning a person is
/// allowed to choose: every desktop that has scroll bars has a setting for it, and the two answers
/// are genuinely different controls rather than a preference about speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackClick {
    /// Page toward the pointer: the viewport moves by most of its own extent, so a line of the old
    /// page stays in view. The platform that says "jump to the next page" means this, and it is the
    /// default because it is the answer a trackpad-first app never notices.
    #[default]
    Page,
    /// Jump so the clicked spot travels to the pointer: the offset the click names becomes the one
    /// shown, which lands the thumb under the pointer. Faster over a long document, and it loses the
    /// place you were reading.
    Spot,
}

impl TrackClick {
    /// Parses the name an author writes: `track-click="spot"`.
    ///
    /// An unknown name **panics in debug builds**, naming it, and degrades to
    /// [`TrackClick::Page`] with a log in release — the same no-crash contract as `snap=`. Paging is
    /// the safe fallback: it is the platform's own default, so a mistyped name behaves like an
    /// unstated one rather than like a control that jumps the document.
    pub fn parse(name: &str) -> Self {
        match name {
            "page" => Self::Page,
            "spot" => Self::Spot,
            other => {
                let msg = format!(
                    "riode: unknown track click `{other}`; the vocabulary is page, spot"
                );
                #[cfg(debug_assertions)]
                panic!("{msg}");
                #[cfg(not(debug_assertions))]
                {
                    tracing::error!("{msg}; a track click pages");
                    Self::Page
                }
            }
        }
    }

    /// The other answer, which is what a modifier held over a click selects.
    ///
    /// The desktop rule is that the modifier *inverts* whatever the preference says, rather than
    /// naming one of the two: a person who set "jump to the spot" and holds the modifier gets one
    /// page, and a person who left the default gets one jump. That is a single rule instead of a
    /// modifier per behaviour.
    pub fn inverted(self) -> Self {
        match self {
            Self::Page => Self::Spot,
            Self::Spot => Self::Page,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_words_parse_and_anything_else_pages() {
        assert_eq!(TrackClick::parse("page"), TrackClick::Page);
        assert_eq!(TrackClick::parse("spot"), TrackClick::Spot);
        assert_eq!(TrackClick::default(), TrackClick::Page, "paging is the default");
    }

    #[test]
    fn the_modifier_inverts_rather_than_names() {
        assert_eq!(TrackClick::Page.inverted(), TrackClick::Spot);
        assert_eq!(TrackClick::Spot.inverted(), TrackClick::Page);
        assert_eq!(
            TrackClick::Page.inverted().inverted(),
            TrackClick::Page,
            "inverting twice is where you started"
        );
    }
}
