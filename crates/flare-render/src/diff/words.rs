//! The markup of a changed paragraph compared by word.

use super::{Piece, tag};
use crate::html::escape_into;

/// A piece of a changed paragraph's markup, after each run of removed or
/// added tokens is split into its word and the whitespace at its ends.
enum Part<'a> {
    /// Text both versions hold.
    Same(&'a str),
    /// Whitespace that only one version holds. `added` says which version,
    /// and `alone` says that it was a whole run with no word in it.
    Gap {
        text: &'a str,
        added: bool,
        alone: bool,
    },
    /// The words of a removed or added run, from its first word to its
    /// last, in `del` or `ins`.
    Mark(&'static str, &'a str),
}

/// A changed paragraph compared by word: each run of removed or added
/// tokens in one element.
///
/// Whitespace at either end of a run stays outside its mark, so a mark
/// starts and ends at a word and no tinted space shows at a line wrap.
/// Whitespace is never doubled: where whitespace from both versions meets
/// at one point, the added version's is written and the removed version's
/// is dropped. A run of only removed whitespace that nothing replaces
/// keeps its mark, so the reader still sees it was removed. A removed run
/// that an added run replaces with no whitespace between them gets one
/// space, so the marks never touch.
pub(super) fn words(out: &mut String, pieces: &[Piece<'_>]) {
    let mut runs: Vec<(Option<&'static str>, String)> = Vec::new();
    for piece in pieces {
        let (element, text) = tag(*piece);
        match runs.last_mut() {
            Some((open, run)) if *open == element => run.push_str(text),
            _ => runs.push((element, text.to_owned())),
        }
    }
    let mut parts = Vec::new();
    for (element, run) in &runs {
        let word = run.trim();
        match *element {
            None => parts.push(Part::Same(run)),
            Some(element) if word.is_empty() => parts.push(Part::Gap {
                text: run,
                added: element == "ins",
                alone: true,
            }),
            Some(element) => {
                let at = run.len() - run.trim_start().len();
                let added = element == "ins";
                for (text, part) in [
                    (run.get(..at).unwrap_or_default(), None),
                    (word, Some(Part::Mark(element, word))),
                    (run.get(at + word.len()..).unwrap_or_default(), None),
                ] {
                    match part {
                        Some(mark) => parts.push(mark),
                        None if !text.is_empty() => parts.push(Part::Gap {
                            text,
                            added,
                            alone: false,
                        }),
                        None => {}
                    }
                }
            }
        }
    }
    write(out, &parts);
}

/// Writes `parts`, settling each point where whitespace from the two
/// versions meets.
fn write(out: &mut String, parts: &[Part<'_>]) {
    let mut gaps: Vec<&Part<'_>> = Vec::new();
    let mut last: Option<&str> = None;
    for part in parts {
        match part {
            Part::Gap { .. } => gaps.push(part),
            Part::Same(text) => {
                meet(out, &gaps, last, None);
                escape_into(out, text);
                (gaps, last) = (Vec::new(), None);
            }
            Part::Mark(element, word) => {
                meet(out, &gaps, last, Some(*element));
                out.push_str(&format!("<{element}>"));
                escape_into(out, word);
                out.push_str(&format!("</{element}>"));
                (gaps, last) = (Vec::new(), Some(*element));
            }
        }
    }
    meet(out, &gaps, last, None);
}

/// Writes the whitespace at one point between `last` and `next`, the marks
/// on either side of it, from the gaps that meet there.
fn meet(out: &mut String, gaps: &[&Part<'_>], last: Option<&str>, next: Option<&str>) {
    let found = |wanted: fn(bool, bool) -> bool| {
        gaps.iter().find_map(|gap| match gap {
            Part::Gap { text, added, alone } if wanted(*added, *alone) => Some(*text),
            _ => None,
        })
    };
    if let Some(text) = found(|added, _| added).or_else(|| found(|_, alone| !alone)) {
        escape_into(out, text);
    } else if let Some(text) = found(|_, _| true) {
        out.push_str("<del>");
        escape_into(out, text);
        out.push_str("</del>");
    } else if last == Some("del") && next == Some("ins") {
        out.push(' ');
    }
}
