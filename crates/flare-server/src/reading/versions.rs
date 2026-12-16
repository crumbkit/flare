//! The version picker in the line under the header and the banner above it
//! on an older version, as artboards 08, 09 and 15 of the signed Flare page
//! mockups draw them. Both work with no script: the picker is a `<details>`
//! element whose entries are links.

use crate::docs::escape;
use crate::sharing::Reading;

/// The address of version `number` of share `id`: the share's own address
/// for the latest, so the latest always reads as one page.
fn address(id: &str, number: u32, latest: u32) -> String {
    if number == latest {
        format!("/s/{}", escape(id))
    } else {
        format!("/s/{}?version={number}", escape(id))
    }
}

/// The version shown, as the line under the header names it: plain text
/// for a share with one version, and otherwise a picker that lists every
/// version newest first, marks the shown one and labels the latest.
pub(super) fn picker(reading: &Reading) -> String {
    if reading.latest <= 1 {
        return format!("version {}", reading.version);
    }
    let entries: String = (1..=reading.latest)
        .rev()
        .map(|number| {
            let shown = number == reading.version;
            let tag = match (number == reading.latest, shown) {
                (true, true) => "<span class=\"tag\">latest \u{b7} shown</span>",
                (true, false) => "<span class=\"tag\">latest</span>",
                (false, true) => "<span class=\"tag\">shown</span>",
                (false, false) => "",
            };
            format!(
                "<li><a href=\"{href}\"{current}><span>Version {number}</span>{tag}</a></li>",
                href = address(&reading.id, number, reading.latest),
                current = if shown { " aria-current=\"page\"" } else { "" },
            )
        })
        .collect();
    format!(
        "<details class=\"picker\"><summary>version {version}</summary><ul class=\"vlist\" aria-label=\"Versions\">{entries}</ul></details>",
        version = reading.version,
    )
}

/// The banner of a version older than the latest, with a link to the
/// latest and, for a Markdown share, a link that compares the two, or
/// nothing on the latest version.
pub(super) fn banner(reading: &Reading) -> String {
    if reading.version >= reading.latest {
        return String::new();
    }
    let compare = if reading.framed() {
        String::new()
    } else {
        format!(
            "<a href=\"/s/{id}/compare?from={version}&amp;to={latest}\">Compare with the latest</a>",
            id = escape(&reading.id),
            version = reading.version,
            latest = reading.latest,
        )
    };
    format!(
        "<div class=\"older\" role=\"note\"><span>You are reading version {version}. The latest is version {latest}.</span><span class=\"row\"><a href=\"/s/{id}\">Read the latest</a>{compare}</span></div>\n",
        version = reading.version,
        latest = reading.latest,
        id = escape(&reading.id),
    )
}
