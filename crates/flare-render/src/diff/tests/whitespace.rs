//! Whitespace at the ends of a run: it stays outside the mark, and the
//! rendered page never shows whitespace that neither version has.

use proptest::prelude::*;

use super::{compared, copied};

/// Each `<del>` and `<ins>` in `html`, as its element and its text.
fn marks(html: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<del").or_else(|| rest.find("<ins")) {
        let at = [rest.find("<del"), rest.find("<ins")]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(at);
        let element = &rest[at + 1..at + 4];
        let open = rest[at..].find('>').map_or(rest.len(), |end| at + end + 1);
        let close = format!("</{element}>");
        let end = rest[open..]
            .find(&close)
            .map_or(rest.len(), |end| open + end);
        found.push((element, &rest[open..end]));
        rest = &rest[(end + close.len()).min(rest.len())..];
    }
    found
}

/// Every maximal run of two or more whitespace characters in `text`.
fn gaps(text: &str) -> Vec<&str> {
    text.split(|character: char| !character.is_whitespace())
        .filter(|gap| gap.chars().count() > 1)
        .collect()
}

/// The page's copied text holds no whitespace run that neither version
/// has, and every mark starts and ends at a word, except a mark that holds
/// only removed whitespace.
///
/// "Neither version has" is checked without positions: a run in the
/// copied text must appear inside a whitespace run of either version.
/// That is weaker than checking the point the run comes from, but it
/// catches every doubling of a boundary's whitespace.
fn assert_whitespace_kept(old: &str, new: &str) -> Result<(), TestCaseError> {
    let html = compared(old, new).html;
    let text = copied(&html);
    let had: Vec<&str> = gaps(old).into_iter().chain(gaps(new)).collect();
    for gap in gaps(&text) {
        prop_assert!(
            had.iter().any(|run| run.contains(gap)),
            "{gap:?} in {text:?} from {old:?} to {new:?}: {html}"
        );
    }
    for (element, marked) in marks(&html) {
        let word = !marked.trim().is_empty();
        let ends = marked.trim() == marked;
        prop_assert!(
            (word && ends) || (element == "del" && !word),
            "<{element}>{marked:?} from {old:?} to {new:?}: {html}"
        );
    }
    Ok(())
}

fn kept(old: &str, new: &str) {
    if let Err(failure) = assert_whitespace_kept(old, new) {
        panic!("{failure}");
    }
}

#[test]
fn a_removed_word_before_a_line_break_leaves_no_blank_line() {
    let comparison = compared("one two \nthree\n", "one\nthree\n");
    assert_eq!(comparison.html, "<div>one <del>two</del>\nthree\n</div>");
    kept("one two \nthree\n", "one\nthree\n");
}

#[test]
fn a_removed_word_between_spaces_leaves_the_new_spaces_once() {
    let comparison = compared("x a y\n", "x  y\n");
    assert_eq!(comparison.html, "<div>x <del>a</del>  y\n</div>");
    kept("x a y\n", "x  y\n");
}

#[test]
fn a_removed_word_before_tabs_leaves_the_new_tab_once() {
    let comparison = compared("a b \tc\n", "a\tc\n");
    assert_eq!(comparison.html, "<div>a <del>b</del>\tc\n</div>");
    kept("a b \tc\n", "a\tc\n");
}

#[test]
fn a_removed_word_before_a_line_break_leaves_no_space_before_the_break() {
    let comparison = compared("alpha beta gamma delta\n", "alpha beta\ndelta\n");
    assert_eq!(
        comparison.html,
        "<div>alpha beta <del>gamma</del>\ndelta\n</div>"
    );
    kept("alpha beta gamma delta\n", "alpha beta\ndelta\n");
}

/// The first counterexample the property below found: a removed tab that
/// two added tabs replace.
#[test]
fn removed_whitespace_that_added_whitespace_replaces_is_written_once() {
    let comparison = compared("\ta", "\t\ta ");
    assert_eq!(comparison.html, "<div>\t\ta </div>");
    kept("\ta", "\t\ta ");
}

proptest! {
    #[test]
    fn whitespace_is_never_doubled_and_marks_end_at_words(
        old in "[ab \t\n]{0,16}",
        new in "[ab \t\n]{0,16}",
    ) {
        assert_whitespace_kept(&old, &new)?;
    }
}
