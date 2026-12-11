// Responsibility: `Chord` — one key press reduced to the shape a binding is written against, plus its string spelling.
//
// The reducer is the whole point. A chord is written by a human and compared against an event the
// platform produced, and those two disagree in ways that are easy to miss: the platform folds
// shift into the character, calls the shortcut modifier Cmd on one OS and Ctrl on another, and
// reports the same physical key as `K` or `k` depending on caps lock. All of that is settled here,
// once, so a binding table only ever compares normalized chords.

use riode_core::input::keyboard::{KeyCode, KeyEvent, Mods};
use std::fmt;
use std::str::FromStr;

/// A key press with its modifiers, normalized so two spellings of the same press compare equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub mods: Mods,
    pub code: KeyCode,
}

/// A chord string that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordError(pub String);

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Chord {
    pub fn new(mods: Mods, code: KeyCode) -> Self {
        Chord { mods, code }.normalized()
    }

    /// The normalization, idempotent and applied by every constructor.
    ///
    /// Three folds, each undoing a way the platform's report differs from the written chord:
    ///
    /// - **Shift on a printable is dropped.** The platform already turned `Shift+1` into `'!'`, so
    ///   a binding for `!` must not also have to say `Shift`.
    /// - **Letters are upper-cased.** Caps lock and shift both change the case the platform
    ///   reports; a shortcut that only fires with one of them is a bug.
    /// - **Nothing else changes.** `Shift+Tab` keeps its shift, because Tab is not a character and
    ///   the shift is the only thing distinguishing the two presses.
    pub fn normalized(mut self) -> Self {
        if self.code.is_printable() {
            self.mods.shift = false;
        }
        if let KeyCode::Char(c) = &mut self.code {
            if let Some(upper) = c.to_uppercase().next() {
                *c = upper;
            }
        }
        self
    }

    /// The chord an event stands for — the exact inverse of [`Chord::matches`], exposed because a
    /// dispatcher needs to record a press to match against a sequence prefix.
    pub fn from_event(event: &KeyEvent) -> Chord {
        Chord {
            mods: event.mods(),
            code: event.code.clone(),
        }
        .normalized()
    }

    /// Whether this press is the chord.
    pub fn matches(&self, event: &KeyEvent) -> bool {
        let press = Chord::from_event(event);
        press.mods == self.mods && press.code == self.code
    }

    /// Whether this chord types a character rather than invoking a command.
    ///
    /// The rule that keeps an editor usable: an unmodified printable is the user typing, so it must
    /// never reach a single-letter global binding.
    pub fn is_typing(&self) -> bool {
        self.mods.is_empty() && self.code.is_printable()
    }
}

impl fmt::Display for Chord {
    /// The canonical spelling: `Primary`, then the platform's plain modifier, then `Alt`, `Shift`,
    /// then the key. One order, so two bindings that mean the same press print the same string.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.mods.primary() {
            parts.push("Primary".into());
        }
        if self.mods.secondary() {
            parts.push(if Mods::PRIMARY_IS_META { "Ctrl" } else { "Meta" }.into());
        }
        if self.mods.alt {
            parts.push("Alt".into());
        }
        if self.mods.shift {
            parts.push("Shift".into());
        }
        parts.push(self.code.name());
        f.write_str(&parts.join("+"))
    }
}

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut semantic = SemanticSet::default();
        let mut key: Option<&str> = None;
        for part in text.split('+') {
            let part = part.trim();
            if part.is_empty() {
                return Err(ChordError(format!("empty segment in `{text}`")));
            }
            match parse_modifier(part) {
                Some(modifier) => {
                    if key.is_some() {
                        return Err(ChordError(format!(
                            "`{part}` comes after the key in `{text}`"
                        )));
                    }
                    semantic.set(modifier);
                }
                None => {
                    if key.replace(part).is_some() {
                        return Err(ChordError(format!("two keys in `{text}`")));
                    }
                }
            }
        }
        let key = key.ok_or_else(|| ChordError(format!("no key in `{text}`")))?;
        let code = key
            .parse::<KeyCode>()
            .map_err(|why| ChordError(format!("{why} in `{text}`")))?;
        Ok(Chord {
            mods: semantic.resolve(),
            code,
        }
        .normalized())
    }
}

/// Splits a sequence spelling — `"Ctrl+K Ctrl+C"` — into its chords.
///
/// A binding may be a sequence, and the parser is where the two spellings are kept apart: whitespace
/// is the only separator, so a chord can never contain one.
pub fn parse_sequence(text: &str) -> Result<Vec<Chord>, ChordError> {
    let chords = text
        .split_whitespace()
        .map(|part| part.parse::<Chord>())
        .collect::<Result<Vec<_>, _>>()?;
    if chords.is_empty() {
        return Err(ChordError(format!("no chords in `{text}`")));
    }
    Ok(chords)
}

/// Which modifier a written name means.
///
/// `Primary` is the portable one; `Ctrl` and `Meta` name a flag literally, because a chord that says
/// `Ctrl` on a Mac means control, not the shortcut modifier. Keeping the distinction is what lets
/// `"Ctrl+A"` round-trip on every platform.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Semantic {
    Primary,
    Ctrl,
    Meta,
    Alt,
    Shift,
}

#[derive(Default)]
struct SemanticSet {
    primary: bool,
    ctrl: bool,
    meta: bool,
    alt: bool,
    shift: bool,
}

impl SemanticSet {
    fn set(&mut self, modifier: Semantic) {
        match modifier {
            Semantic::Primary => self.primary = true,
            Semantic::Ctrl => self.ctrl = true,
            Semantic::Meta => self.meta = true,
            Semantic::Alt => self.alt = true,
            Semantic::Shift => self.shift = true,
        }
    }

    /// Turns the written names into the flags an event reports.
    ///
    /// This is the one place the platform convention is applied, per the keymap contract: resolve
    /// at install, never per event.
    fn resolve(&self) -> Mods {
        let (ctrl, meta) = if Mods::PRIMARY_IS_META {
            (self.ctrl, self.meta || self.primary)
        } else {
            (self.ctrl || self.primary, self.meta)
        };
        Mods {
            ctrl,
            alt: self.alt,
            shift: self.shift,
            meta,
        }
    }
}

fn parse_modifier(part: &str) -> Option<Semantic> {
    match part.to_ascii_lowercase().as_str() {
        "primary" | "cmdorctrl" | "mod" => Some(Semantic::Primary),
        "ctrl" | "control" => Some(Semantic::Ctrl),
        "cmd" | "command" | "meta" | "super" | "win" => Some(Semantic::Meta),
        "alt" | "option" | "opt" => Some(Semantic::Alt),
        "shift" => Some(Semantic::Shift),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        text.parse().unwrap()
    }

    #[test]
    fn primary_is_the_platform_shortcut_modifier() {
        let parsed = chord("Primary+A");
        assert!(parsed.mods.primary());
        assert_eq!(parsed.mods.meta, Mods::PRIMARY_IS_META);
        assert_eq!(parsed.mods.ctrl, !Mods::PRIMARY_IS_META);
    }

    #[test]
    fn an_event_matches_the_chord_it_was_written_as() {
        let mut event = KeyEvent::new(KeyCode::Char('a'));
        event.ctrl = !Mods::PRIMARY_IS_META;
        event.meta = Mods::PRIMARY_IS_META;
        assert!(chord("Primary+A").matches(&event));
        // The other platform's convention is a different chord.
        event.ctrl = Mods::PRIMARY_IS_META;
        event.meta = !Mods::PRIMARY_IS_META;
        assert!(!chord("Primary+A").matches(&event));
    }

    #[test]
    fn shift_on_a_letter_folds_into_the_character() {
        let mut shifted = KeyEvent::new(KeyCode::Char('K'));
        shifted.shift = true;
        assert!(chord("Shift+K").matches(&shifted));
        assert!(chord("K").matches(&shifted));
        assert!(chord("k").matches(&shifted));
        // …and the fold is a no-op on the written form too.
        assert_eq!(chord("Shift+K"), chord("K"));
    }

    #[test]
    fn shift_on_a_named_key_is_kept() {
        let mut shifted = KeyEvent::new(KeyCode::Tab);
        shifted.shift = true;
        assert!(chord("Shift+Tab").matches(&shifted));
        assert!(!chord("Tab").matches(&shifted));
    }

    #[test]
    fn a_chord_round_trips_through_its_canonical_spelling() {
        for text in ["Primary+A", "Ctrl+Shift+Tab", "Alt+Left", "Space", "PageDown"] {
            let parsed = chord(text);
            let printed = parsed.to_string();
            assert_eq!(
                printed.parse::<Chord>().unwrap(),
                parsed,
                "round trip of {text} via {printed}"
            );
        }
    }

    #[test]
    fn a_malformed_chord_says_what_is_wrong() {
        assert!("".parse::<Chord>().is_err());
        assert!("Primary+".parse::<Chord>().is_err());
        assert!("K+Ctrl".parse::<Chord>().is_err());
        assert!("Ctrl+K+Shift".parse::<Chord>().is_err());
        assert!("Primary+NotAKey".parse::<Chord>().is_err());
    }

    #[test]
    fn a_sequence_is_whitespace_separated() {
        let chords = parse_sequence("Ctrl+K Ctrl+C").unwrap();
        assert_eq!(chords.len(), 2);
        assert_eq!(chords[0].code, KeyCode::Char('K'));
        assert_eq!(chords[1].code, KeyCode::Char('C'));
        assert!(parse_sequence("   ").is_err());
    }

    #[test]
    fn only_an_unmodified_printable_is_typing() {
        assert!(chord("A").is_typing());
        assert!(!chord("Primary+A").is_typing());
        assert!(!chord("Tab").is_typing());
        assert!(!chord("Shift+Tab").is_typing());
    }
}
