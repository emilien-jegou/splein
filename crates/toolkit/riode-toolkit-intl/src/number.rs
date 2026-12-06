// Responsibility: Number styles, and the locale-neutral literal the decimal formatter parses.

// The formatting itself is ICU4X's (`icu_decimal`): grouping positions, the
// decimal separator, the minus sign and the numbering system (`-u-nu-arab`) are
// all CLDR data, and every hand-rolled `/1024` ladder in a shell today gets at
// least one of them wrong. What lives here is the *choice* of style and the
// bridge from an `f64` to ICU's exact decimal.

/// What a number means, because the same digits are grouped the same way and
/// decorated differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumberStyle {
    /// `1,234.5` / `1 234,5`.
    Decimal,
    /// `42 %` / `42%` — the value is a fraction (`0.42` is 42 percent).
    Percent,
    /// `1.4 MB` — a byte count, scaled by 1024 and labelled by the catalog.
    Bytes,
}

impl NumberStyle {
    /// How the value is transformed before grouping.
    pub fn scale(self) -> f64 {
        match self {
            Self::Decimal => 1.0,
            Self::Percent => 100.0,
            Self::Bytes => 1024.0,
        }
    }

    /// Whether the style appends a unit the catalog supplies.
    pub fn has_unit(self) -> bool {
        matches!(self, Self::Percent | Self::Bytes)
    }
}

/// The byte ladder's rungs, largest last.
///
/// 1024, not 1000: a shell prints file sizes and transfer rates, and a file
/// manager that says 1.4 MB for 1.4 MiB disagrees with `du`. The *label* is the
/// catalog's, so a translator can spell it "Mo".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteUnit {
    /// Bytes.
    B,
    /// Kibibytes.
    KiB,
    /// Mebibytes.
    MiB,
    /// Gibibytes.
    GiB,
    /// Tebibytes.
    TiB,
    /// Pebibytes.
    PiB,
}

impl ByteUnit {
    /// Every rung, smallest first.
    pub const LADDER: [Self; 6] = [Self::B, Self::KiB, Self::MiB, Self::GiB, Self::TiB, Self::PiB];

    /// The next rung up, `None` at the top of the ladder.
    ///
    /// One match rather than an index into `LADDER`: the walk below needs the
    /// successor, and a position that has to be turned back into a rung is the
    /// arithmetic that used to be an `as`.
    pub fn next(self) -> Option<Self> {
        match self {
            Self::B => Some(Self::KiB),
            Self::KiB => Some(Self::MiB),
            Self::MiB => Some(Self::GiB),
            Self::GiB => Some(Self::TiB),
            Self::TiB => Some(Self::PiB),
            Self::PiB => None,
        }
    }

    /// The catalog key holding this unit's label.
    pub fn key(self) -> &'static str {
        match self {
            Self::B => "byte.b",
            Self::KiB => "byte.kib",
            Self::MiB => "byte.mib",
            Self::GiB => "byte.gib",
            Self::TiB => "byte.tib",
            Self::PiB => "byte.pib",
        }
    }
}

/// A byte count as a mantissa and its rung.
///
/// Whole bytes below 1024 stay whole; above it the mantissa is rounded to one
/// decimal, which is what every file manager shows and what makes a size column
/// readable.
pub fn byte_parts(bytes: f64) -> (f64, ByteUnit) {
    if !bytes.is_finite() || bytes < 1024.0 {
        return (bytes.max(0.0), ByteUnit::B);
    }
    // The rung is walked by comparison, not taken from a `log` and cast back
    // into an index: it is the last rung the count still reaches.
    let mut unit = ByteUnit::B;
    let mut divisor = 1.0;
    while let Some(next) = unit.next() {
        if bytes < divisor * 1024.0 {
            break;
        }
        unit = next;
        divisor *= 1024.0;
    }
    let mut scaled = round_to_one_decimal(bytes / divisor);
    // Rounding happens *before* the rung is final: 1_048_575.9 is not
    // "1024 KB", it is "1 MB", and a ladder that picks the rung from the
    // unrounded value prints the boundary case wrong every time.
    if scaled >= 1024.0 {
        if let Some(next) = unit.next() {
            unit = next;
            scaled = round_to_one_decimal(bytes / (divisor * 1024.0));
        }
    }
    (scaled, unit)
}

/// The mantissa as a size column shows it: one decimal place.
fn round_to_one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// A locale-neutral literal ICU can parse: an optional sign, digits, and a `.`
/// with up to three places, with trailing zeros removed.
///
/// `{:.3}` in Rust is the one formatting step that must not be localized — ICU
/// reads this string and re-renders it with the locale's own separators and
/// digits. Passing an already-localized string here would double-convert.
pub fn decimal_literal(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut text = format!("{value:.3}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    // `-0` is not a number anyone wants to read.
    if text == "-0" {
        return "0".to_string();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_are_trimmed_and_neutral() {
        assert_eq!(decimal_literal(1234.5), "1234.5");
        assert_eq!(decimal_literal(1234.0), "1234");
        assert_eq!(decimal_literal(-0.0001), "0");
    }

    #[test]
    fn bytes_climb_the_ladder() {
        assert_eq!(byte_parts(512.0), (512.0, ByteUnit::B));
        let (mantissa, unit) = byte_parts(1_468_006.0);
        assert_eq!(unit, ByteUnit::MiB);
        assert!((mantissa - 1.4).abs() < 0.05);
    }
}
