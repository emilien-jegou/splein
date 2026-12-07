// Responsibility: Parses birth-date literals and converts dates to ages.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BirthDateSpec {
    Age(u32),
    Date { month: u32, day: u32, year: u32 },
    Unavailable,
}

const fn digits(bytes: &[u8], start: usize, end: usize) -> Option<u32> {
    let mut value = 0u32;
    let mut index = start;
    while index < end {
        let byte = bytes[index];
        if byte < b'0' || byte > b'9' {
            return None;
        }
        value = match value.checked_mul(10) {
            Some(value) => value,
            None => return None,
        };
        // `u8 as u32` widens, so no range is being promised; `u32::from` is not const yet.
        value = match value.checked_add((byte - b'0') as u32) {
            Some(value) => value,
            None => return None,
        };
        index += 1;
    }
    Some(value)
}

const fn leap_year(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

const fn valid_month_day(month: u32, day: u32, year: u32) -> bool {
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year(year) => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= max_day
}

/// Parses `Nyo`, `MM-DD-YYYY`, or `00-00-YYYY` in a const context.
pub(super) const fn parse_birth_date(input: &str) -> BirthDateSpec {
    let bytes = input.as_bytes();
    if bytes.len() >= 3 && bytes[bytes.len() - 2] == b'y' && bytes[bytes.len() - 1] == b'o' {
        return match digits(bytes, 0, bytes.len() - 2) {
            Some(age) => BirthDateSpec::Age(age),
            None => panic!("invalid age literal; expected `Nyo`"),
        };
    }
    if bytes.len() != 10 || bytes[2] != b'-' || bytes[5] != b'-' {
        panic!("invalid birth date; expected `MM-DD-YYYY`, `00-00-YYYY`, or `Nyo`");
    }
    let month = match digits(bytes, 0, 2) {
        Some(value) => value,
        None => panic!("invalid birth date month"),
    };
    let day = match digits(bytes, 3, 5) {
        Some(value) => value,
        None => panic!("invalid birth date day"),
    };
    let year = match digits(bytes, 6, 10) {
        Some(value) => value,
        None => panic!("invalid birth date year"),
    };
    if year == 0 || (month == 0 && day != 0) || (month != 0 && !valid_month_day(month, day, year)) {
        panic!("invalid birth date calendar value");
    }
    BirthDateSpec::Date { month, day, year }
}

pub(super) fn parse_dynamic(input: &str) -> Option<BirthDateSpec> {
    let bytes = input.as_bytes();
    if bytes.len() >= 3 && bytes.ends_with(b"yo") {
        return digits(bytes, 0, bytes.len() - 2).map(BirthDateSpec::Age);
    }
    if bytes.len() != 10 || bytes[2] != b'-' || bytes[5] != b'-' {
        return None;
    }
    let month = digits(bytes, 0, 2)?;
    let day = digits(bytes, 3, 5)?;
    let year = digits(bytes, 6, 10)?;
    if year == 0 || (month == 0 && day != 0) || (month != 0 && !valid_month_day(month, day, year)) {
        return None;
    }
    Some(BirthDateSpec::Date { month, day, year })
}

pub(super) fn age_at(spec: BirthDateSpec) -> Option<u32> {
    match spec {
        BirthDateSpec::Age(age) => Some(age),
        BirthDateSpec::Unavailable => None,
        BirthDateSpec::Date { month, day, year } => {
            let seconds = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs();
            let (current_year, current_month, current_day) =
                civil_from_days(i64::try_from(seconds / 86_400).unwrap_or(i64::MAX));
            if year > current_year {
                return None;
            }
            let birthday_passed =
                (month == 0 && day == 0) || (current_month, current_day) >= (month, day);
            if year == current_year && !birthday_passed {
                return None;
            }
            Some(current_year - year - u32::from(!birthday_passed))
        }
    }
}

fn civil_from_days(days: i64) -> (u32, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    // A calendar year, month and day are what the arithmetic above produced: `try_from` is
    // the proof, and an impossible value lands on the end of the range rather than wrapping
    // into a different date.
    (
        u32::try_from(year).unwrap_or(u32::MAX),
        u32::try_from(month).unwrap_or_default(),
        u32::try_from(day).unwrap_or_default(),
    )
}
