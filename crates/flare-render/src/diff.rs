//! The comparison of two versions of a Markdown share, word by word, for
//! the compare page of artboards 10 to 12 of the signed Flare page
//! mockups.
//!
//! [`compare`] splits each version's Markdown into words and the
//! whitespace between them, diffs the two token lists with similar's
//! Myers algorithm, and writes the newer version's source with removed
//! words in `<del>` and added words in `<ins>`, one `<div>` for each
//! paragraph. A paragraph ends at whitespace that holds a blank line. More
//! than three unchanged paragraphs in a row fold into one `<details>`
//! element that says how many it holds, and a document's unchanged title
//! heading stays outside any fold. Whitespace that starts an added run
//! stays outside its mark. Every text is escaped.
//!
//! The word pass has a deadline. similar stops at the deadline and returns
//! a coarser but valid diff without saying so, so the pass compares the
//! clock with the deadline after the call. When the deadline has passed,
//! or more than [`MAX_RUNS`] runs changed, the comparison runs again by
//! whole lines, with a deadline of its own, and says so. Both passes count
//! the words added and removed.

use crate::html::escape_into;
use similar::{Algorithm, DiffOp, capture_diff_slices_deadline};
use std::time::{Duration, Instant};

/// The most runs of changed words the page marks word by word. Past it the
/// comparison falls back to whole lines.
pub(crate) const MAX_RUNS: usize = 5000;

/// The deadline of the line pass.
const LINE_BUDGET: Duration = Duration::from_millis(500);

/// What changed from one version's Markdown to another's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// The newer version's source, escaped, with removed text in `<del>`,
    /// added text in `<ins>` and unchanged paragraphs folded.
    pub html: String,
    /// The words added.
    pub added: usize,
    /// The words removed.
    pub removed: usize,
    /// Whether the comparison fell back to whole lines, whose removed and
    /// added lines carry the class `ln`.
    pub by_line: bool,
}

/// How the texts were split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Word,
    Line,
}

impl Unit {
    /// The tokens of `text`: maximal runs of whitespace and of other
    /// characters for words, and lines with their line ends for lines.
    fn split(self, text: &str) -> Vec<&str> {
        match self {
            Self::Line => text.split_inclusive('\n').collect(),
            Self::Word => {
                let mut tokens = Vec::new();
                let mut start = 0;
                let mut space = None;
                for (at, character) in text.char_indices() {
                    let here = character.is_whitespace();
                    if space.is_some_and(|before| before != here) {
                        tokens.extend(text.get(start..at));
                        start = at;
                    }
                    space = Some(here);
                }
                tokens.extend(text.get(start..).filter(|rest| !rest.is_empty()));
                tokens
            }
        }
    }

    /// Whether an unchanged `token` ends a paragraph: whitespace that holds
    /// a blank line, or a blank line.
    fn breaks(self, token: &str) -> bool {
        token.trim().is_empty()
            && match self {
                Self::Word => token.matches('\n').count() >= 2,
                Self::Line => true,
            }
    }
}

/// One token of the merged text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    Same(&'a str),
    Gone(&'a str),
    New(&'a str),
}

/// A paragraph's pieces, or the unchanged whitespace between two.
#[derive(Debug)]
enum Item<'a> {
    Paragraph(Vec<Piece<'a>>),
    Break(&'a str),
}

/// Compares `old` with `new`, word by word when the word pass finishes
/// within `budget` and changes at most 5,000 runs, and by whole
/// lines otherwise.
#[must_use]
pub fn compare(old: &str, new: &str, budget: Duration) -> Comparison {
    compare_within(old, new, budget, MAX_RUNS)
}

/// [`compare`] with `most` in place of [`MAX_RUNS`].
fn compare_within(old: &str, new: &str, budget: Duration, most: usize) -> Comparison {
    let (old_words, new_words) = (Unit::Word.split(old), Unit::Word.split(new));
    let deadline = Instant::now() + budget;
    let ops =
        capture_diff_slices_deadline(Algorithm::Myers, &old_words, &new_words, Some(deadline));
    let runs = ops
        .iter()
        .filter(|op| !matches!(op, DiffOp::Equal { .. }))
        .count();
    if Instant::now() < deadline && runs <= most {
        return written(Unit::Word, &old_words, &new_words, &ops);
    }
    let (old_lines, new_lines) = (Unit::Line.split(old), Unit::Line.split(new));
    let deadline = Instant::now() + LINE_BUDGET;
    let ops =
        capture_diff_slices_deadline(Algorithm::Myers, &old_lines, &new_lines, Some(deadline));
    written(Unit::Line, &old_lines, &new_lines, &ops)
}

/// Adds `piece` to the last paragraph of `items`, or starts one.
fn add<'a>(items: &mut Vec<Item<'a>>, piece: Piece<'a>) {
    if let Some(Item::Paragraph(pieces)) = items.last_mut() {
        pieces.push(piece);
    } else {
        items.push(Item::Paragraph(vec![piece]));
    }
}

/// The tokens of `tokens` from `start`, `len` of them.
fn slice<'t, 'a>(tokens: &'t [&'a str], start: usize, len: usize) -> &'t [&'a str] {
    tokens
        .get(start..start.saturating_add(len))
        .unwrap_or_default()
}

/// The comparison that `ops` describe between the tokens `old` and `new`.
fn written(unit: Unit, old: &[&str], new: &[&str], ops: &[DiffOp]) -> Comparison {
    let mut items = Vec::new();
    let (mut added, mut removed) = (0, 0);
    for op in ops {
        let (gone, came) = match *op {
            DiffOp::Equal { new_index, len, .. } => {
                for token in slice(new, new_index, len) {
                    if unit.breaks(token) {
                        items.push(Item::Break(token));
                    } else {
                        add(&mut items, Piece::Same(token));
                    }
                }
                continue;
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => (slice(old, old_index, old_len), &[][..]),
            DiffOp::Insert {
                new_index, new_len, ..
            } => (&[][..], slice(new, new_index, new_len)),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (
                slice(old, old_index, old_len),
                slice(new, new_index, new_len),
            ),
        };
        for token in gone {
            removed += token.split_whitespace().count();
            add(&mut items, Piece::Gone(token));
        }
        for token in came {
            added += token.split_whitespace().count();
            add(&mut items, Piece::New(token));
        }
    }
    Comparison {
        html: html(unit, &items),
        added,
        removed,
        by_line: unit == Unit::Line,
    }
}

/// The most unchanged paragraphs in a row that the page shows open. A
/// longer run folds.
const OPEN_RUN: usize = 3;

/// A run of unchanged paragraphs, with the whitespace between each two.
#[derive(Debug, Default)]
struct Run {
    paragraphs: Vec<String>,
    between: Vec<String>,
}

impl Run {
    /// Writes the run to `out` and empties it: each paragraph in its own
    /// `<div>` for a run of up to [`OPEN_RUN`], and one fold for a longer
    /// run.
    fn flush(&mut self, out: &mut String) {
        let count = self.paragraphs.len();
        if count > OPEN_RUN {
            out.push_str(&format!(
                "<details class=\"fold\"><summary>{count} unchanged paragraphs</summary><div>"
            ));
            for (at, paragraph) in self.paragraphs.iter().enumerate() {
                if let Some(between) = at.checked_sub(1).and_then(|at| self.between.get(at)) {
                    escape_into(out, between);
                }
                escape_into(out, paragraph);
            }
            out.push_str("</div></details>");
        } else {
            for paragraph in &self.paragraphs {
                out.push_str("<div>");
                escape_into(out, paragraph);
                out.push_str("</div>");
            }
        }
        *self = Self::default();
    }
}

/// The markup of `items`. A document's first paragraph stays outside any
/// fold when it is unchanged and a level-one heading, as the title.
fn html(unit: Unit, items: &[Item<'_>]) -> String {
    let mut out = String::new();
    let mut run = Run::default();
    let mut gap = String::new();
    let mut first = true;
    for item in items {
        match item {
            Item::Break(text) => {
                if !run.paragraphs.is_empty() {
                    gap.push_str(text);
                }
            }
            Item::Paragraph(pieces)
                if pieces.iter().all(|piece| matches!(piece, Piece::Same(_))) =>
            {
                let text: String = pieces
                    .iter()
                    .filter_map(|piece| match piece {
                        Piece::Same(text) => Some(*text),
                        _ => None,
                    })
                    .collect();
                if first && is_title(&text) {
                    out.push_str("<div>");
                    escape_into(&mut out, &text);
                    out.push_str("</div>");
                } else {
                    if !run.paragraphs.is_empty() {
                        run.between.push(std::mem::take(&mut gap));
                    }
                    run.paragraphs.push(text);
                }
                gap.clear();
            }
            Item::Paragraph(pieces) => {
                run.flush(&mut out);
                gap.clear();
                out.push_str("<div>");
                match unit {
                    Unit::Word => words(&mut out, pieces),
                    Unit::Line => lines(&mut out, pieces),
                }
                out.push_str("</div>");
            }
        }
        if matches!(item, Item::Paragraph(_)) {
            first = false;
        }
    }
    run.flush(&mut out);
    out
}

/// Whether `paragraph` is a heading of the kind a document's title uses:
/// an ATX heading, a `#` run indented by at most three spaces and followed
/// by a space, a tab or the line's end, or a setext heading, a line
/// underlined by `=` or `-`. This reads only the shape of the first two
/// lines, as CommonMark's heading rules give it; it ignores a heading
/// inside a container such as a block quote, and it accepts a `-` line that
/// CommonMark would read as a thematic break after a blank line, which a
/// paragraph cannot hold. Parse the paragraph with pulldown-cmark here if
/// the comparison ever needs more than this.
fn is_title(paragraph: &str) -> bool {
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

/// The element that marks a piece, or `None` for unchanged text.
fn tag(piece: Piece<'_>) -> (Option<&'static str>, &str) {
    match piece {
        Piece::Same(text) => (None, text),
        Piece::Gone(text) => (Some("del"), text),
        Piece::New(text) => (Some("ins"), text),
    }
}

/// A changed paragraph compared by word: each run of removed or added
/// tokens in one element.
fn words(out: &mut String, pieces: &[Piece<'_>]) {
    let mut open: Option<&str> = None;
    for piece in pieces {
        let (element, text) = tag(*piece);
        // Whitespace that starts an added run stays outside its mark, so
        // the mark begins at the first added word.
        if element == Some("ins") && open != element && text.trim().is_empty() {
            if let Some(closing) = open.take() {
                out.push_str(&format!("</{closing}>"));
            }
            escape_into(out, text);
            continue;
        }
        if open != element {
            if let Some(closing) = open {
                out.push_str(&format!("</{closing}>"));
            }
            // A removed word that an added word replaces gets one space
            // between the two marks, outside both, so they do not touch
            // and copied text reads as two words.
            if open == Some("del") && element == Some("ins") {
                out.push(' ');
            }
            if let Some(opening) = element {
                out.push_str(&format!("<{opening}>"));
            }
            open = element;
        }
        escape_into(out, text);
    }
    if let Some(closing) = open {
        out.push_str(&format!("</{closing}>"));
    }
}

/// A changed paragraph compared by line: each line in its own element,
/// without its line end, which the element's display stands for.
fn lines(out: &mut String, pieces: &[Piece<'_>]) {
    for piece in pieces {
        let (element, text) = tag(*piece);
        let element = element.unwrap_or("span");
        out.push_str(&format!("<{element} class=\"ln\">"));
        escape_into(
            out,
            text.strip_suffix('\n')
                .unwrap_or(text)
                .trim_end_matches('\r'),
        );
        out.push_str(&format!("</{element}>"));
    }
}

#[cfg(test)]
mod tests;
