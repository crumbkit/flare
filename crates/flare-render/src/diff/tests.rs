//! The comparison of two versions' Markdown, against artboards 10 to 12 of
//! the signed Flare page mockups.

use super::*;

/// A budget no diff on these small texts comes near.
const AMPLE: Duration = Duration::from_secs(5);

fn compared(old: &str, new: &str) -> Comparison {
    compare(old, new, AMPLE)
}

#[test]
fn an_inserted_word_is_underlined_and_counted_as_added() {
    let comparison = compared("The ferry sails.\n", "The night ferry sails.\n");
    assert!(!comparison.by_line);
    assert_eq!((comparison.added, comparison.removed), (1, 0));
    assert!(
        comparison
            .html
            .contains("The <ins>night </ins>ferry sails."),
        "{}",
        comparison.html
    );
    assert!(!comparison.html.contains("<del>"), "{}", comparison.html);
}

#[test]
fn a_removed_word_is_struck_through_and_counted_as_removed() {
    let comparison = compared("The night ferry sails.\n", "The ferry sails.\n");
    assert_eq!((comparison.added, comparison.removed), (0, 1));
    assert!(
        comparison
            .html
            .contains("The <del>night </del>ferry sails."),
        "{}",
        comparison.html
    );
    assert!(!comparison.html.contains("<ins>"), "{}", comparison.html);
}

#[test]
fn a_changed_table_cell_marks_only_the_cell_inside_its_paragraph() {
    let old = "| Service | Memory |\n| --- | --- |\n| indexer | 512 MB |\n";
    let new = "| Service | Memory |\n| --- | --- |\n| indexer | 1024 MB |\n";
    let comparison = compared(old, new);
    assert_eq!((comparison.added, comparison.removed), (1, 1));
    assert!(
        comparison.html.contains(
            "<div>| Service | Memory |\n| --- | --- |\n| indexer | <del>512</del><ins>1024</ins> MB |\n</div>"
        ),
        "{}",
        comparison.html
    );
}

#[test]
fn a_moved_paragraph_is_removed_where_it_was_and_added_where_it_went() {
    let old = "First line.\n\nMoved line.\n\nLast line.\n";
    let new = "Moved line.\n\nFirst line.\n\nLast line.\n";
    let comparison = compared(old, new);
    assert_eq!((comparison.added, comparison.removed), (2, 2));
    assert!(comparison.html.contains("<del>"), "{}", comparison.html);
    assert!(comparison.html.contains("<ins>"), "{}", comparison.html);
    assert!(comparison.html.contains("Moved"), "{}", comparison.html);
    assert!(comparison.html.contains("First"), "{}", comparison.html);
}

#[test]
fn markdown_that_holds_a_script_comes_out_escaped_in_unchanged_and_added_text() {
    let old = "<script>alert(1)</script>\n\nPlain.\n";
    let new = "<script>alert(1)</script>\n\nPlain <b onclick=\"x\">bold</b>.\n";
    let comparison = compared(old, new);
    assert!(!comparison.html.contains("<script"), "{}", comparison.html);
    assert!(!comparison.html.contains("<b "), "{}", comparison.html);
    assert!(
        comparison
            .html
            .contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{}",
        comparison.html
    );
    assert!(
        comparison
            .html
            .contains("&lt;b onclick=&quot;x&quot;&gt;bold&lt;/b&gt;.</ins>"),
        "{}",
        comparison.html
    );
}

#[test]
fn a_passed_deadline_compares_by_line_and_still_counts_the_words() {
    let old = "Keep this line.\n\nThe ferry sails at nine.\n";
    let new = "Keep this line.\n\nThe ferry sails at ten.\n";
    let comparison = compare(old, new, Duration::ZERO);
    assert!(comparison.by_line);
    assert_eq!((comparison.added, comparison.removed), (5, 5));
    assert!(
        comparison
            .html
            .contains("<del class=\"ln\">The ferry sails at nine.</del>"),
        "{}",
        comparison.html
    );
    assert!(
        comparison
            .html
            .contains("<ins class=\"ln\">The ferry sails at ten.</ins>"),
        "{}",
        comparison.html
    );
    let ample = compared(old, new);
    assert!(!ample.by_line);
    assert_eq!((ample.added, ample.removed), (1, 1));
}

#[test]
fn more_changed_runs_than_the_limit_compare_by_line_and_as_many_compare_by_word() {
    let text = |runs: usize, changed: &str| -> String {
        (0..runs)
            .map(|_| format!("same {changed}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let over = compare_within(&text(4, "old"), &text(4, "new"), AMPLE, 3);
    assert!(over.by_line);
    assert_eq!((over.added, over.removed), (8, 8));
    let at = compare_within(&text(3, "old"), &text(3, "new"), AMPLE, 3);
    assert!(!at.by_line);
    assert_eq!((at.added, at.removed), (3, 3));
    assert_eq!(MAX_RUNS, 5000);
}

#[test]
fn two_or_more_unchanged_paragraphs_fold_and_a_single_one_shows() {
    let old = "# Notes\n\nOne.\n\nTwo.\n\nThree.\n\nThe ferry sails.\n\nAfter.\n";
    let new = "# Notes\n\nOne.\n\nTwo.\n\nThree.\n\nThe night ferry sails.\n\nAfter.\n";
    let comparison = compared(old, new);
    assert!(
        comparison.html.contains(
            "<details class=\"fold\"><summary>4 unchanged paragraphs</summary><div># Notes\n\nOne.\n\nTwo.\n\nThree.</div></details>"
        ),
        "{}",
        comparison.html
    );
    assert!(
        comparison.html.ends_with("<div>After.\n</div>"),
        "{}",
        comparison.html
    );
}

#[test]
fn two_versions_with_the_same_text_fold_into_one_run_and_count_nothing() {
    let text = "One.\n\nTwo.\n\nThree.\n";
    let comparison = compared(text, text);
    assert_eq!((comparison.added, comparison.removed), (0, 0));
    assert!(!comparison.by_line);
    assert_eq!(
        comparison.html,
        "<details class=\"fold\"><summary>3 unchanged paragraphs</summary><div>One.\n\nTwo.\n\nThree.\n</div></details>"
    );
}
