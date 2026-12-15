//! The usage page and its JSON, as artboards 29, 31 and 33 of the signed
//! Flare page mockups draw them: the time of the count, one tile per
//! count, a two-series line chart of the last 12 complete weeks labelled
//! at the line ends, the same numbers in a table under it, and a foot that
//! says what the page leaves out. The server draws the whole page under
//! the hosted site's header, in the deployment's brand and the reader's
//! theme. It loads only the header menus' script, when the build embedded
//! it, so its menus close on Escape and when focus leaves them; without
//! the script they still open and close as `<details>` elements.

use super::Counted;
use crate::appearance::Look;
use crate::docs::escape;
use crate::header::header;
use crate::reading::script_tags;
use flare_contract::{UsageReport, UsageWeek, utc};
use flare_core::WeekCount;
use std::fmt::Write as _;

/// The header's links on this page. No link marks it, because no header
/// link reaches the page.
const NAV: &str = "<a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a>";

/// The words under the chart's heading.
const WEEKS_NOTE: &str = "Monday to Sunday, in UTC.";

/// The foot's words.
const FOOT: &str = "This page counts what the stores hold. Page views, sign-ins and refusals are not counted here; they stay in the server's log lines.";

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

/// The parts of a UTC time: year, month from 1, day, hour and minute.
fn parts(seconds: u64) -> (String, usize, String, String, String) {
    let stamp = utc(seconds);
    let piece = |range: std::ops::Range<usize>| stamp.get(range).unwrap_or_default().to_owned();
    let month = piece(5..7).parse().unwrap_or(1);
    let day = piece(8..10).trim_start_matches('0').to_owned();
    (piece(0..4), month, day, piece(11..13), piece(14..16))
}

fn month_name(month: usize) -> &'static str {
    MONTHS.get(month.wrapping_sub(1)).copied().unwrap_or("")
}

/// "Counted at 21:05 UTC on 13 December 2026."
pub(crate) fn stamp(seconds: u64) -> String {
    let (year, month, day, hour, minute) = parts(seconds);
    format!(
        "Counted at {hour}:{minute} UTC on {day} {} {year}.",
        month_name(month)
    )
}

/// A week's label, such as "14 Sep".
pub(crate) fn week_label(seconds: u64) -> String {
    let (_, month, day, _, _) = parts(seconds);
    format!("{day} {}", month_name(month).get(..3).unwrap_or(""))
}

/// A count with commas between each group of three digits, such as "1,186".
pub(crate) fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The tiles: each count with its name.
fn tiles(counted: &Counted, teams: bool) -> String {
    let usage = &counted.usage;
    let mut rows = vec![
        (usage.documents, "Documents"),
        (usage.versions, "Versions published"),
        (usage.sharers, "People who have shared a document"),
        (usage.everyone, "Documents shared with everyone signed in"),
        (usage.comments, "Comments"),
        (usage.responses, "Responses"),
    ];
    if teams {
        rows.push((usage.teams, "Teams"));
    }
    let mut out = String::from("<div class=\"stats\">");
    for (number, name) in rows {
        let _ = write!(
            out,
            "<div class=\"stat\"><b>{}</b><span>{name}</span></div>",
            grouped(number)
        );
    }
    out.push_str("</div>");
    out
}

/// The table under the chart.
fn table(weeks: &[WeekCount]) -> String {
    let mut out = String::from(
        "<div class=\"tbl\"><table><thead><tr><th scope=\"col\">Week of</th><th scope=\"col\">Documents shared</th><th scope=\"col\">People who shared</th></tr></thead><tbody>",
    );
    for week in weeks {
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            week_label(week.start.as_secs()),
            grouped(week.documents),
            grouped(week.sharers)
        );
    }
    out.push_str("</tbody></table></div>");
    out
}

/// The page's path, to which its appearance menu returns.
pub(crate) const PATH: &str = "/flare/usage";

/// The usage page for the signed-in `reader`, drawn with `look`, loading
/// the menus entry script `menus` when the build embedded one.
pub(crate) fn html(
    look: &Look<'_>,
    reader: &str,
    counted: &Counted,
    teams: bool,
    menus: Option<&str>,
) -> String {
    let weeks = &counted.usage.weeks;
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare usage\">\n{header}<main class=\"screen\">\n<div class=\"narrow\"><div class=\"page-head\"><h1>Usage</h1><span class=\"stamp\">{stamp}</span></div>{tiles}<section class=\"panel\" aria-labelledby=\"weekly\"><h2 id=\"weekly\">Each week, the last {count} complete weeks</h2><p class=\"muted\">{WEEKS_NOTE}</p>{chart}{table}</section><p class=\"foot-note\">{FOOT}</p></div>\n</main>\n</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head("Usage"),
        script = script_tags(&menus.into_iter().collect::<Vec<_>>()),
        header = header(look, reader, NAV, PATH),
        stamp = escape(&stamp(counted.at.as_secs())),
        tiles = tiles(counted, teams),
        count = weeks.len(),
        chart = super::chart::svg(weeks),
        table = table(weeks),
    )
}

/// The same counts as a JSON document.
pub(crate) fn json(counted: &Counted, teams: bool) -> String {
    let usage = &counted.usage;
    let report = UsageReport {
        counted_at: utc(counted.at.as_secs()),
        documents: usage.documents,
        versions_published: usage.versions,
        people_who_shared: usage.sharers,
        shared_with_everyone: usage.everyone,
        comments: usage.comments,
        responses: usage.responses,
        teams: teams.then_some(usage.teams),
        weeks: usage
            .weeks
            .iter()
            .map(|week| UsageWeek {
                week_of: utc(week.start.as_secs())
                    .get(..10)
                    .unwrap_or_default()
                    .to_owned(),
                documents_shared: week.documents,
                people_who_shared: week.sharers,
            })
            .collect(),
    };
    serde_json::to_string(&report).unwrap_or_default()
}

/// The page's rules, which follow the server's own in the stylesheet.
pub(crate) const CSS: &str = r#"
/* flare-server: the usage page (Flare page mockups, artboards 28 to 33) */
body.usage { background: var(--app); color: var(--fg); font-family: var(--font-body); font-size: 14px; line-height: 1.45; --series-1: oklch(46% .15 230); --series-2: oklch(42% .11 150); }
@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) body.usage { --series-1: oklch(78% .11 230); --series-2: oklch(80% .13 150); } }
:root[data-theme="dark"] body.usage { --series-1: oklch(78% .11 230); --series-2: oklch(80% .13 150); }
.usage *, .usage *::before, .usage *::after { box-sizing: border-box; }
.usage :is(h1, h2, p) { margin: 0; }
.usage .narrow { max-width: 900px; width: 100%; margin-inline: auto; display: flex; flex-direction: column; gap: 16px; min-width: 0; }
.usage .page-head { display: flex; flex-direction: column; gap: 4px; }
.usage .page-head h1 { font-size: 22px; line-height: 1.25; font-weight: 600; text-wrap: balance; }
.usage .stamp, .usage .muted { font-size: 13px; color: var(--muted); }
.usage .stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 200px), 1fr)); gap: 1px; background: var(--line-soft); border: 1px solid var(--line); border-radius: var(--radius); overflow: hidden; }
.usage .stat { background: var(--card); padding: 14px 16px; display: flex; flex-direction: column; gap: 2px; }
.usage .stat b { font-size: 26px; font-weight: 600; font-variant-numeric: tabular-nums; }
.usage .stat span { font-size: 13px; color: var(--muted); }
.usage .panel { background: var(--card); border: 1px solid var(--line); border-radius: var(--radius); padding: 14px 16px; display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.usage .panel h2 { font-size: 16px; line-height: 1.25; font-weight: 600; }
.usage .chart { width: 100%; height: auto; display: block; }
.usage .chart .grid { stroke: var(--line-soft); stroke-width: 1; }
.usage .chart .ax { fill: var(--muted); font: 11px var(--font-body); }
.usage .chart .s1 { fill: none; stroke: var(--series-1); stroke-width: 2; }
.usage .chart .s2 { fill: none; stroke: var(--series-2); stroke-width: 2; stroke-dasharray: 5 3; }
.usage .chart .s1d { fill: var(--series-1); }
.usage .chart .s2d { fill: var(--series-2); }
.usage .chart .line-end { font: 500 12px var(--font-body); }
.usage .chart .s1t { fill: var(--series-1); }
.usage .chart .s2t { fill: var(--series-2); }
.usage .tbl { overflow-x: auto; }
.usage .tbl table { border-collapse: collapse; font-size: 13px; width: 100%; font-variant-numeric: tabular-nums; }
.usage .tbl th { text-align: left; color: var(--muted); font-weight: 600; padding: 6px 12px 6px 0; border-bottom: 1px solid var(--line-strong); }
.usage .tbl td { padding: 5px 12px 5px 0; border-bottom: 1px solid var(--line-soft); }
.usage .tbl td + td, .usage .tbl th + th { text-align: right; }
.usage .foot-note { font-size: 12px; color: var(--muted); }
.usage a:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
@media (max-width: 640px) {
  .usage .screen { padding: 20px 16px 28px; }
  .usage .bar { padding: 10px 16px; }
}
"#;

#[cfg(test)]
mod tests;
