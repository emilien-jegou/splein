// Responsibility: Resolves a timeline position literal into a cursor time against the entry it follows.

/// Where a timeline entry starts, in the string form the builder accepts.
///
/// Every variant resolves to seconds when the entry is inserted, so the engine
/// never sees a position. `<` and `>` are the previous entry's start and end,
/// and a label is a named time recorded by
/// [`TimelineBuilder::label`](crate::anim::timeline_seq::TimelineBuilder::label).
///
/// The grammar exists because an overlap written as seconds is hand arithmetic
/// over durations that silently breaks when one duration changes:
///
/// ```ignore
/// timeline()
///     .then(Segment::new(0.0, 100.0).transition(fade), write_a)
///     .at().position("<").segment(Segment::new(0.0, 50.0).transition(slide)).write(write_b).call()
///     .at().position("-=0.3").segment(Segment::new(0.0, 1.0).transition(glow)).write(write_c).call()
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum Position {
    /// `"<"` — where the previous entry started.
    PrevStart,
    /// `">"` — where the previous entry ended.
    PrevEnd,
    /// `"<+=0.2"`, `"<-=0.3"` — the previous start, offset in seconds.
    PrevStartOffset(f32),
    /// `"+=0.2"`, `"-=0.3"` — the previous end, offset in seconds. The bare
    /// form is the GSAP convention: an entry with no position starts where the
    /// previous one ended, so `-=` is relative to that end.
    PrevEndOffset(f32),
    /// `"mid"`, `"mid+=0.2"` — a labelled time, offset in seconds.
    Label {
        /// The label as written on the builder.
        name: String,
        /// Seconds added to the labelled time.
        offset: f32,
    },
    /// `"1.5"` — an absolute time from the timeline start.
    Seconds(f32),
}

impl Position {
    /// Parses a position literal, or `None` when the string is not one.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        match s {
            "<" => return Some(Self::PrevStart),
            ">" => return Some(Self::PrevEnd),
            "start" => return Some(Self::Seconds(0.0)),
            "end" => return Some(Self::PrevEnd),
            _ => {}
        }
        if let Some(rest) = s.strip_prefix('<') {
            return Self::offset(rest).map(Self::PrevStartOffset);
        }
        if let Some(rest) = s.strip_prefix('>') {
            return Self::offset(rest).map(Self::PrevEndOffset);
        }
        if s.starts_with(['+', '-']) {
            return Self::offset(s).map(Self::PrevEndOffset);
        }
        if let Some(split) = s.find("+=").or_else(|| s.find("-=")) {
            let (name, rest) = s.split_at(split);
            if name.is_empty() {
                return None;
            }
            return Self::offset(rest).map(|offset| Self::Label {
                name: name.to_string(),
                offset,
            });
        }
        if let Ok(seconds) = s.parse::<f32>() {
            return Some(Self::Seconds(seconds));
        }
        // Anything left is a label: a name is any token that is not a number,
        // and an unknown one is reported when it resolves, not here.
        Some(Self::Label {
            name: s.to_string(),
            offset: 0.0,
        })
    }

    /// Parses a literal, panicking in debug builds and logging in release —
    /// the same no-crash contract as [`Transition`](crate::anim::Transition)
    /// and the foundation literals.
    ///
    /// The release fallback is the previous entry's end, which is what an entry
    /// with no position at all gets, so a typo degrades to the sequence the
    /// author probably meant rather than to an overlap at zero.
    pub fn from_literal(s: &str) -> Self {
        match Self::parse(s) {
            Some(position) => position,
            None => {
                let msg = format!(
                    "riode: invalid timeline position `{s}`; expected `<`, `>`, `+=`/`-=`, `label[+-=offset]`, or seconds; using the previous entry's end"
                );
                #[cfg(debug_assertions)]
                panic!("{msg}");
                #[cfg(not(debug_assertions))]
                {
                    tracing::error!("{msg}");
                    Self::PrevEnd
                }
            }
        }
    }

    /// The cursor time this position names, given the entry just inserted and
    /// the labels recorded so far.
    pub(crate) fn resolve(&self, previous: Option<(f32, f32)>, labels: &[(String, f32)]) -> f32 {
        let (start, end) = match previous {
            Some((start, duration)) => (start, start + duration),
            // The first entry has nothing to be relative to, so `<` and `>`
            // both name the start of the timeline.
            None => (0.0, 0.0),
        };
        match self {
            Self::PrevStart => start,
            Self::PrevEnd => end,
            Self::PrevStartOffset(offset) => start + offset,
            Self::PrevEndOffset(offset) => end + offset,
            Self::Seconds(seconds) => *seconds,
            Self::Label { name, offset } => {
                match labels.iter().rev().find(|(label, _)| label == name) {
                    Some((_, at)) => at + offset,
                    None => Self::unknown_label(name, *offset, end),
                }
            }
        }
    }

    /// Reads the sign and magnitude of an `+=`/`-=` suffix.
    fn offset(s: &str) -> Option<f32> {
        let rest = s.trim();
        let sign = match rest.chars().next()? {
            '+' => 1.0,
            '-' => -1.0,
            _ => return None,
        };
        let magnitude = rest[1..].trim_start_matches('=').trim();
        magnitude.parse::<f32>().ok().map(|seconds| sign * seconds)
    }

    fn unknown_label(name: &str, offset: f32, fallback: f32) -> f32 {
        let msg = format!(
            "riode: timeline position names unknown label `{name}`; expected a label set with `TimelineBuilder::label`; using the previous entry's end"
        );
        tracing::error!("{msg}");
        fallback + offset
    }
}

impl From<f32> for Position {
    fn from(seconds: f32) -> Self {
        Self::Seconds(seconds)
    }
}

impl From<&str> for Position {
    fn from(literal: &str) -> Self {
        Self::from_literal(literal)
    }
}

impl std::str::FromStr for Position {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        Self::parse(s).ok_or_else(|| {
            format!(
                "invalid timeline position `{s}`; expected `<`, `>`, `+=`/`-=`, `label[+-=offset]`, or seconds"
            )
        })
    }
}
