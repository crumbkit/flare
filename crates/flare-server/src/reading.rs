//! The reading page of a Markdown share at `/s/<id>`, in the signed Flare
//! mockup's layout (artboard 01): a header with the flare name and the
//! reader's initials, then the article with a line naming who shared it,
//! with whom, the version and the date, the comment count linked to the
//! comments, the response count linked to the responses, the title, and
//! the rendered document, in HTML equal to what
//! `GET /api/shares/{id}/document` answers. The header links to the Inbox with no count;
//! the Inbox page alone shows what is new. Beside it is the Shared by me
//! link. It has no Search link; the change that builds that page adds it.
//!
//! On a share with more than one version, the version in the line is a
//! picker that lists every version, and a version older than the latest
//! carries a banner that links to the latest and to the comparison of the
//! two (`versions.rs`, artboards 08, 09 and 15 of the signed Flare page
//! mockups).
//!
//! The body names the share, the version shown and the activity cursor
//! of the head read before the page's other reads, and the seen entry
//! script stores them as the reader's seen marker once the page loads. A
//! page whose head did not read names none, so it stores no marker.
//!
//! Below the article, the responses section of artboard 04 and then the
//! comments section of artboard 03 each hold only a heading and a loading
//! line. The comments entry script, which every page loads, reads the
//! responses and the thread and draws each section in its place. When that
//! script never runs, a line saying the section did not load shows after
//! ten seconds (the `.late` rule in docs.rs). A Markdown page with no
//! response the reader can open has no responses section and no response
//! count; an HTML page has neither yet.
//!
//! For the share's owner and its admins, the header also holds a Share
//! placeholder naming the share, and the page loads the sharing entry
//! script, which draws the Share button there and opens the sharing
//! dialog. A reader gets neither.
//!
//! Below the article, the foot says the page was shared with Flare. For a
//! reader who has never shared a flare on a site that sets a get flare
//! address, the foot also holds the Get Flare link of the signed badge
//! mockup (option a), which opens that address in a new tab.

use crate::appearance::Look;
use crate::docs::escape;
use crate::header::header_with;
use crate::sharing::{Count, Reading, ResponseCount};
use flare_render::Article;

/// The months, as the date on the page names them.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Up to two capital letters for `address`: the first letters of the first
/// two words of its local part, or the first two letters of a one-word local
/// part.
pub(crate) fn initials(address: &str) -> String {
    let local = address.split('@').next().unwrap_or_default();
    let words: Vec<&str> = local
        .split(['.', '_', '-', '+'])
        .filter(|word| !word.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
        [only] => only.chars().take(2).collect(),
        [] => String::from("?"),
    };
    letters.to_uppercase()
}

/// The date of `seconds` since 1970 as the page shows it, such as
/// "21 Nov 2026", and as an RFC 3339 time for the `<time>` element.
pub(crate) fn date(seconds: u64) -> (String, String) {
    let stamp = flare_contract::utc(seconds);
    let mut parts = stamp.get(..10).unwrap_or_default().split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return (stamp.clone(), stamp);
    };
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month.wrapping_sub(1)))
        .copied()
        .unwrap_or(month);
    let day = day.trim_start_matches('0');
    (format!("{day} {month} {year}"), stamp)
}

/// The comment count as the line under the header shows it, in the words
/// of the comments section's heading, such as "2 comments, 1 reply".
fn count(count: Count) -> String {
    let plural = |number: u32, one: &str, many: &str| {
        format!("{number} {}", if number == 1 { one } else { many })
    };
    if count.comments == 0 {
        return String::from("No comments");
    }
    let comments = plural(count.comments, "comment", "comments");
    if count.replies == 0 {
        comments
    } else {
        format!("{comments}, {}", plural(count.replies, "reply", "replies"))
    }
}

/// The response count as the line under the header shows it, such as
/// "3 responses", or "50+ responses" when more follow the first page, or
/// `None` when the reader can open no response on the first page.
fn response_count(count: ResponseCount) -> Option<String> {
    if count.shown == 0 {
        return None;
    }
    let more = if count.more { "+" } else { "" };
    let noun = if count.shown == 1 && !count.more {
        "response"
    } else {
        "responses"
    };
    Some(format!("{}{more} {noun}", count.shown))
}

/// Whether the page holds the responses section: a Markdown page whose
/// responses did not load, so its script tries again, or one whose first
/// page holds a response or says more follow.
fn lists_responses(reading: &Reading) -> bool {
    !reading.framed()
        && reading
            .responses
            .is_none_or(|count| count.shown > 0 || count.more)
}

/// The chips under the line: the comment count and the response count,
/// each linked to its section, or nothing when there is neither.
fn chips(reading: &Reading) -> String {
    let comments = reading.comments.map(|comments| {
        format!(
            "<a class=\"chip\" href=\"#comments\">{}</a>",
            count(comments)
        )
    });
    let responses = reading
        .responses
        .filter(|_| !reading.framed())
        .and_then(response_count)
        .map(|text| format!("<a class=\"chip\" href=\"#responses\">{text}</a>"));
    let links: String = comments.into_iter().chain(responses).collect();
    if links.is_empty() {
        links
    } else {
        format!("<div class=\"row\">{links}</div>")
    }
}

/// The line under the header: who shared the share, with whom, the version
/// and the date, then the comment and response counts linked to their
/// sections.
fn meta_line(reading: &Reading) -> String {
    let owner = if reading.own {
        String::from("you")
    } else {
        format!("<b>{}</b>", escape(&reading.owner))
    };
    let with = match &reading.with {
        None => String::from("you"),
        Some(grantees) if grantees.is_empty() => String::from("no one yet"),
        Some(grantees) => grantees
            .iter()
            .map(|grantee| format!("<span class=\"mono\">{}</span>", escape(grantee)))
            .collect::<Vec<_>>()
            .join(", "),
    };
    let (shown, stamp) = date(reading.published);
    let chips = chips(reading);
    let asked = if reading.asked.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"asked\"><b>Asked for access</b><span>{}</span></div>",
            escape(&reading.asked.join(", "))
        )
    };
    format!(
        "<div class=\"share-meta\"><div class=\"line\"><span class=\"who\" aria-hidden=\"true\">{initials}</span><span>Shared by {owner} with {with}</span><span>\u{b7} {version} \u{b7} <time datetime=\"{stamp}\">{shown}</time></span></div>{asked}{chips}</div>\n",
        initials = escape(&initials(&reading.owner)),
        version = versions::picker(reading),
        stamp = escape(&stamp),
        shown = escape(&shown),
    )
}

/// The flame mark of the Get Flare link, as the badge mockup draws it.
const FLAME: &str = "<svg viewBox=\"0 0 16 16\" aria-hidden=\"true\"><path d=\"M8.6 0.8c.3 2.2-.7 3.3-1.8 4.5C5.7 6.5 4.5 7.8 4.5 9.9c0 2.2 1.6 3.8 3.5 3.8s3.5-1.5 3.5-3.6c0-1.2-.5-2.1-1-2.9-.3 1-.9 1.5-1.6 1.7.4-2.6.2-5.4-.3-8.1z\"/></svg>";

/// The page's foot: the note, and the Get Flare link when the reading
/// carries an address.
fn foot(reading: &Reading) -> String {
    let link = reading.badge.as_deref().map_or_else(String::new, |address| {
        format!(
            "<a class=\"badge\" href=\"{href}\" target=\"_blank\" rel=\"noopener noreferrer\" aria-label=\"Get Flare, opens in a new tab\">{FLAME}Get Flare<span class=\"arr\" aria-hidden=\"true\">\u{2197}</span></a>",
            href = escape(address),
        )
    });
    format!(
        "<footer class=\"share-foot\"><span class=\"note\">Shared with Flare</span>{link}</footer>\n"
    )
}

/// The responses section between the article and the comments, or nothing
/// when the page lists no responses. The comments entry script reads the
/// share from its data attribute.
fn responses(reading: &Reading) -> String {
    if !lists_responses(reading) {
        return String::new();
    }
    format!(
        "<section id=\"responses\" class=\"responses\" aria-labelledby=\"responses-heading\" data-flare=\"{id}\"><div class=\"thread\"><div class=\"section-head\"><h2 id=\"responses-heading\">Responses</h2><span class=\"status\">Loading responses</span></div><p class=\"late\">The responses did not load. Reload the page to try again.</p></div></section>\n",
        id = escape(&reading.id),
    )
}

/// The comments section below the article. The comments entry script
/// reads the share, the version and the owner from its data attributes.
fn comments(reading: &Reading) -> String {
    format!(
        "<section id=\"comments\" class=\"comments\" aria-labelledby=\"comments-heading\" data-flare=\"{id}\" data-version=\"{version}\" data-owner=\"{owner}\"><div class=\"thread\"><div class=\"section-head\"><h2 id=\"comments-heading\">Comments</h2><span class=\"status\">Loading comments</span></div><p class=\"late\">The comments did not load. Reload the page to try again.</p></div></section>\n",
        id = escape(&reading.id),
        version = reading.version,
        owner = escape(&reading.owner),
    )
}

/// The file names of the embedded entry scripts, each absent when the
/// build embedded no bundle.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entries<'a> {
    /// The script that colours code and shows its Copy buttons.
    pub(crate) reading: Option<&'a str>,
    /// The script that draws the comments section.
    pub(crate) comments: Option<&'a str>,
    /// The script that stores the reader's seen marker.
    pub(crate) seen: Option<&'a str>,
    /// The script that draws the Share button and the sharing dialog.
    pub(crate) sharing: Option<&'a str>,
    /// The script that closes the header's menus with Escape and when
    /// focus leaves them.
    pub(crate) menus: Option<&'a str>,
}

/// The entry scripts the page loads: the comments and menus entries
/// always, the seen entry when the page names a marker, the sharing entry
/// when the page holds the Share placeholder, and the reading entry only
/// when the article has code, so a page without code never fetches Shiki. The
/// server draws diagrams, so they need no script.
fn scripts<'a>(reading: &Reading, article: &Article, entries: Entries<'a>) -> Vec<&'a str> {
    let code = entries.reading.filter(|_| article.needs_script());
    code.into_iter()
        .chain(page_scripts(reading, entries))
        .collect()
}

/// The entry scripts that every kind of reading page loads: the comments
/// entry, the seen entry when the page names a marker, the sharing entry
/// when the page holds the Share placeholder, and the menus entry.
fn page_scripts<'a>(reading: &Reading, entries: Entries<'a>) -> Vec<&'a str> {
    let seen = entries.seen.filter(|_| reading.head.is_some());
    let sharing = entries.sharing.filter(|_| reading.with.is_some());
    entries
        .comments
        .into_iter()
        .chain(seen)
        .chain(sharing)
        .chain(entries.menus)
        .collect()
}

/// Whether the page loads any script, so its reply needs the script policy.
pub(crate) fn loads_script(reading: &Reading, article: &Article, entries: Entries<'_>) -> bool {
    !scripts(reading, article, entries).is_empty()
}

/// The whole reading page for `reader`, loading the scripts of `entries`
/// that it needs. The rendered document is the whole content of one element,
/// so a script reads the document's text with nothing of the page's in it.
pub(crate) fn document(
    (look, reading): (&Look<'_>, &Reading),
    reader: &str,
    article: &Article,
    entries: Entries<'_>,
) -> String {
    page(
        (look, reading),
        reader,
        &format!(
            "<div class=\"rendered\">{}</div>\n",
            article.html().as_str()
        ),
        &scripts(reading, article, entries),
    )
}

/// The whole reading page of an uploaded HTML share: `frame` takes the
/// article's place, and the reading entry does not load.
pub(crate) fn framed_document(
    (look, reading): (&Look<'_>, &Reading),
    reader: &str,
    frame: &str,
    entries: Entries<'_>,
) -> String {
    page(
        (look, reading),
        reader,
        frame,
        &page_scripts(reading, entries),
    )
}

/// The module script tags of the entry scripts in `files`.
pub(crate) fn script_tags(files: &[&str]) -> String {
    files
        .iter()
        .map(|file| {
            format!(
                "<script type=\"module\" src=\"/flare/assets/{}\"></script>\n",
                escape(file)
            )
        })
        .collect()
}

/// The Share placeholder for the owner and the admins of the share, where
/// the sharing entry script draws the Share button, or nothing for a
/// reader. It names the share, its title, whether the reader owns it and
/// the deployment's identifier kind, `email` or `username`.
fn share_slot(reading: &Reading) -> String {
    if reading.with.is_none() {
        return String::new();
    }
    format!(
        "<span class=\"share-slot\" data-share-flare=\"{id}\" data-share-title=\"{title}\" data-share-own=\"{own}\" data-share-identity=\"{identity}\"></span>",
        id = escape(&reading.id),
        title = escape(&reading.title),
        own = reading.own,
        identity = escape(reading.identity),
    )
}

/// The body's data attributes that the seen entry script stores as the
/// reader's marker, or nothing when the page names no head.
fn seen_data(reading: &Reading) -> String {
    reading.head.as_deref().map_or_else(String::new, |head| {
        format!(
            " data-seen-flare=\"{id}\" data-seen-cursor=\"{head}\" data-seen-version=\"{version}\"",
            id = escape(&reading.id),
            head = escape(head),
            version = reading.version,
        )
    })
}

/// The path of the version shown, which the appearance menu returns to:
/// the share's own path for the latest.
fn back(reading: &Reading) -> String {
    if reading.version >= reading.latest {
        format!("/s/{}", reading.id)
    } else {
        format!("/s/{}?version={}", reading.id, reading.version)
    }
}

/// The page around `body`, drawn with `look`, loading the entry scripts in
/// `files`. Its appearance menu returns to the version of the share shown.
fn page(
    (look, reading): (&Look<'_>, &Reading),
    reader: &str,
    body: &str,
    files: &[&str],
) -> String {
    format!(
        "<!DOCTYPE html>\n{html}\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n{head}{script}</head>\n<body class=\"flare reading\"{seen}>\n{header}<main class=\"screen\">\n<article class=\"doc\">\n{banner}{meta}<h1>{title}</h1>\n{body}</article>\n{responses}{comments}</main>\n{foot}</body>\n</html>\n",
        html = look.theme.html(),
        head = look.head(&reading.title),
        title = escape(&reading.title),
        script = script_tags(files),
        seen = seen_data(reading),
        header = header_with(
            look,
            reader,
            "<a href=\"/inbox\">Inbox</a><a href=\"/mine\">Shared by me</a>",
            &back(reading),
            &share_slot(reading),
        ),
        banner = versions::banner(reading),
        meta = meta_line(reading),
        responses = responses(reading),
        comments = comments(reading),
        foot = foot(reading),
    )
}

mod versions;

#[cfg(test)]
mod tests;
