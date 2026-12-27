//! The dates that server pages show, from one table of month names.
//!
//! The server writes each date in UTC. A date that a reader sees on the
//! reading page, the uploaded page's caption, Shared by me, the no-access
//! page or the flare command's confirmation page goes in a `<time>` element
//! whose `data-form` names its form, and the menus entry script, which each
//! of those pages loads, writes it again in the reader's own time zone in
//! the same form (`ui/flare/src/dates.ts`). The usage page writes its times
//! without a form, so they stay in UTC, as the page says.

use flare_contract::utc;

/// The months in full. The short form is the first three letters.
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// How a page shows a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// Such as "21 Nov 2026".
    Short,
    /// Such as "21 November 2026".
    Long,
}

impl Form {
    /// The form's name in the `data-form` attribute.
    const fn name(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Long => "long",
        }
    }
}

/// The parts of a UTC time: the year, the month in full, the day without a
/// leading zero, the hour and the minute.
fn parts(seconds: u64) -> (String, &'static str, String, String, String) {
    let stamp = utc(seconds);
    let piece = |range: std::ops::Range<usize>| stamp.get(range).unwrap_or_default().to_owned();
    let month = piece(5..7)
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month.wrapping_sub(1)))
        .copied()
        .unwrap_or_default();
    let day = piece(8..10).trim_start_matches('0').to_owned();
    (piece(0..4), month, day, piece(11..13), piece(14..16))
}

/// A month's name in the short form, such as "Nov".
fn short(month: &str) -> &str {
    month.get(..3).unwrap_or(month)
}

/// The UTC date of `seconds` since 1970 in `form`.
pub(crate) fn date(seconds: u64, form: Form) -> String {
    let (year, month, day, _, _) = parts(seconds);
    let month = match form {
        Form::Short => short(month),
        Form::Long => month,
    };
    format!("{day} {month} {year}")
}

/// The UTC day and short month of `seconds` since 1970, such as "21 Nov".
pub(crate) fn day_month(seconds: u64) -> String {
    let (_, month, day, _, _) = parts(seconds);
    format!("{day} {}", short(month))
}

/// The UTC hour and minute of `seconds` since 1970, such as "23:30".
pub(crate) fn clock(seconds: u64) -> String {
    let (_, _, _, hour, minute) = parts(seconds);
    format!("{hour}:{minute}")
}

/// The `<time>` element of `seconds` since 1970 in `form`, which names the
/// UTC time and the form so that the menus entry can show it in the
/// reader's zone. Its text holds only digits, letters and spaces, so it
/// needs no escaping.
pub(crate) fn element(seconds: u64, form: Form) -> String {
    format!(
        "<time datetime=\"{}\" data-form=\"{}\">{}</time>",
        utc(seconds),
        form.name(),
        date(seconds, form)
    )
}

#[cfg(test)]
mod tests;
