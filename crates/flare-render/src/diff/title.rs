//! The title test for the first paragraph of a compared document.

/// Whether `paragraph` is a heading of the kind a document's title uses:
/// an ATX heading, a `#` run indented by at most three spaces and followed
/// by a space, a tab or the line's end, or a setext heading, a line
/// underlined by `=` or `-`. This reads only the shape of the first two
/// lines, as CommonMark's heading rules give it; it ignores a heading
/// inside a container such as a block quote, and it accepts a `-` line that
/// CommonMark would read as a thematic break after a blank line, which a
/// paragraph cannot hold. Parse the paragraph with pulldown-cmark here if
/// the comparison ever needs more than this.
pub(super) fn is_title(paragraph: &str) -> bool {
    let mut lines = paragraph.lines();
    let first = lines.next().unwrap_or_default();
    let indent = first.len() - first.trim_start_matches(' ').len();
    let atx = indent <= 3 && {
        let rest = first.trim_start_matches(' ');
        let marks = rest.len() - rest.trim_start_matches('#').len();
        (1..=6).contains(&marks)
            && rest
                .get(marks..)
                .is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t']))
    };
    let setext = !first.trim().is_empty()
        && lines.next().is_some_and(|line| {
            let underline = line.trim();
            let indent = line.len() - line.trim_start_matches(' ').len();
            indent <= 3
                && !underline.is_empty()
                && (underline.chars().all(|c| c == '=') || underline.chars().all(|c| c == '-'))
        });
    atx || setext
}
