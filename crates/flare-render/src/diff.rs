//! The comparison of two versions of a Markdown share, word by word, for
//! the compare page of artboards 10 to 12 of the signed Flare page
//! mockups.
//!
//! [`compare`] splits each version's Markdown into words and the
//! whitespace between them, diffs the two token lists with similar's
//! Myers algorithm, and writes the newer version's source with removed
//! words in `<del>` and added words in `<ins>`, one `<div>` for each
//! paragraph. A paragraph ends at whitespace that holds a blank line. Two
//! or more unchanged paragraphs in a row fold into one `<details>` element
//! that says how many it holds. Every text is escaped.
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

/// Writes the unchanged paragraphs of `run` to `out`: one as it is, and two
/// or more folded.
fn flush(out: &mut String, run: &mut String, count: &mut usize) {
    match *count {
        0 => {}
        1 => {
            out.push_str("<div>");
            escape_into(out, run);
            out.push_str("</div>");
        }
        many => {
            out.push_str(&format!(
                "<details class=\"fold\"><summary>{many} unchanged paragraphs</summary><div>"
            ));
            escape_into(out, run);
            out.push_str("</div></details>");
        }
    }
    run.clear();
    *count = 0;
}

/// The markup of `items`.
fn html(unit: Unit, items: &[Item<'_>]) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut count = 0;
    let mut between = String::new();
    for item in items {
        match item {
            Item::Break(text) => {
                if count > 0 {
                    between.push_str(text);
                }
            }
            Item::Paragraph(pieces)
                if pieces.iter().all(|piece| matches!(piece, Piece::Same(_))) =>
            {
                if count > 0 {
                    run.push_str(&between);
                }
                between.clear();
                for piece in pieces {
                    if let Piece::Same(text) = piece {
                        run.push_str(text);
                    }
                }
                count += 1;
            }
            Item::Paragraph(pieces) => {
                flush(&mut out, &mut run, &mut count);
                between.clear();
                out.push_str("<div>");
                match unit {
                    Unit::Word => words(&mut out, pieces),
                    Unit::Line => lines(&mut out, pieces),
                }
                out.push_str("</div>");
            }
        }
    }
    flush(&mut out, &mut run, &mut count);
    out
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
        if open != element {
            if let Some(closing) = open {
                out.push_str(&format!("</{closing}>"));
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
