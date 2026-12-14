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
            .contains("The <ins>night</ins> ferry sails."),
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
            .contains("The <del>night</del> ferry sails."),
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
            "<div>| Service | Memory |\n| --- | --- |\n| indexer | <del>512</del> <ins>1024</ins> MB |\n</div>"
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
fn a_run_of_four_unchanged_paragraphs_folds_and_a_run_of_three_stays_open() {
    let old = "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe ferry sails.\n\nFive.\n\nSix.\n\nSeven.\n\nThe ferry ends.\n";
    let new = "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe night ferry sails.\n\nFive.\n\nSix.\n\nSeven.\n\nThe ferry ends today.\n";
    let comparison = compared(old, new);
    assert!(
        comparison.html.starts_with(
            "<details class=\"fold\"><summary>4 unchanged paragraphs</summary><div>One.\n\nTwo.\n\nThree.\n\nFour.</div></details><div>The <ins>night</ins> ferry sails.</div>"
        ),
        "{}",
        comparison.html
    );
    assert!(
        comparison
            .html
            .contains("</div><div>Five.</div><div>Six.</div><div>Seven.</div><div>The ferry <del>"),
        "{}",
        comparison.html
    );
    assert_eq!(comparison.html.matches("<details").count(), 1);
}

#[test]
fn the_title_heading_stays_outside_the_fold_and_another_first_paragraph_folds() {
    let tail = "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe ferry sails.\n";
    let changed = "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe night ferry sails.\n";
    let titled = compared(
        &format!("# Notes\n\n{tail}"),
        &format!("# Notes\n\n{changed}"),
    );
    assert!(
        titled.html.starts_with(
            "<div># Notes</div><details class=\"fold\"><summary>4 unchanged paragraphs</summary><div>One."
        ),
        "{}",
        titled.html
    );
    let untitled = compared(&format!("Notes\n\n{tail}"), &format!("Notes\n\n{changed}"));
    assert!(
        untitled.html.starts_with(
            "<details class=\"fold\"><summary>5 unchanged paragraphs</summary><div>Notes"
        ),
        "{}",
        untitled.html
    );
}

#[test]
fn an_added_run_that_starts_with_a_space_keeps_the_space_outside_its_mark() {
    let comparison = compared(
        "The old export format.\n",
        "The old export format. Run flare migrate once.\n",
    );
    assert_eq!((comparison.added, comparison.removed), (4, 0));
    assert!(
        comparison
            .html
            .contains("format. <ins>Run flare migrate once.</ins>"),
        "{}",
        comparison.html
    );
    assert!(!comparison.html.contains("<ins> "), "{}", comparison.html);
}

#[test]
fn two_versions_with_the_same_text_count_nothing_and_fold_only_a_run_of_four() {
    let three = compared("One.\n\nTwo.\n\nThree.\n", "One.\n\nTwo.\n\nThree.\n");
    assert_eq!((three.added, three.removed), (0, 0));
    assert!(!three.by_line);
    assert_eq!(
        three.html,
        "<div>One.</div><div>Two.</div><div>Three.\n</div>"
    );
    let four = "One.\n\nTwo.\n\nThree.\n\nFour.\n";
    assert_eq!(
        compared(four, four).html,
        "<details class=\"fold\"><summary>4 unchanged paragraphs</summary><div>One.\n\nTwo.\n\nThree.\n\nFour.\n</div></details>"
    );
}

/// The text a reader copies from `html`: its marks dropped and its
/// entities read back.
fn copied(html: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            other if !inside => text.push(other),
            _ => {}
        }
    }
    text.replace("&amp;", "&")
}

#[test]
fn a_replaced_word_has_one_space_between_its_marks_and_copies_as_both_words() {
    let comparison = compared("It keeps the old format.\n", "It drops the old format.\n");
    assert_eq!((comparison.added, comparison.removed), (1, 1));
    assert!(
        comparison
            .html
            .contains("It <del>keeps</del> <ins>drops</ins> the old"),
        "{}",
        comparison.html
    );
    assert_eq!(copied(&comparison.html), "It keeps drops the old format.\n");
    let added = compared("It keeps the format.\n", "It keeps the old format.\n");
    assert!(!added.html.contains("<del>"), "{}", added.html);
    assert_eq!(copied(&added.html), "It keeps the old format.\n");
}

#[test]
fn whitespace_that_ends_an_added_or_removed_run_stays_after_its_mark() {
    let added = compared("The ferry sails.\n", "The night ferry sails.\n");
    assert!(
        added.html.contains("The <ins>night</ins> ferry"),
        "{}",
        added.html
    );
    let removed = compared("The night ferry sails.\n", "The ferry sails.\n");
    assert!(
        removed.html.contains("The <del>night</del> ferry"),
        "{}",
        removed.html
    );
    let wrapped = compared(
        "Run it.\n",
        "Run it. Run flare migrate once and\nthen restart.\n",
    );
    for html in [&added.html, &removed.html, &wrapped.html] {
        for space in [" </ins>", " </del>", "\n</ins>", "\n</del>"] {
            assert!(!html.contains(space), "{html}");
        }
    }
    assert_eq!(
        copied(&wrapped.html),
        "Run it. Run flare migrate once and\nthen restart.\n"
    );
}

#[test]
fn a_removed_run_that_ends_in_whitespace_gets_no_second_space_before_its_replacement() {
    let comparison = compared("x a y\n", "x b\ny\n");
    assert_eq!((comparison.added, comparison.removed), (1, 1));
    assert!(
        comparison.html.contains("x <del>a</del> <ins>b</ins>\ny"),
        "{}",
        comparison.html
    );
    assert_eq!(copied(&comparison.html), "x a b\ny\n");
    assert!(
        !copied(&comparison.html).contains("  "),
        "{}",
        comparison.html
    );
}

/// The changed text of [`titled`] and its version before the change.
const UNTITLED_TAIL: (&str, &str) = (
    "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe ferry sails.\n",
    "One.\n\nTwo.\n\nThree.\n\nFour.\n\nThe night ferry sails.\n",
);

/// The comparison of two versions that start with `title`.
fn titled(title: &str) -> Comparison {
    let (old, new) = UNTITLED_TAIL;
    compared(&format!("{title}\n\n{old}"), &format!("{title}\n\n{new}"))
}

#[test]
fn a_setext_title_stays_outside_the_fold() {
    for title in ["Notes\n=====", "Notes\n---"] {
        let comparison = titled(title);
        assert!(
            comparison.html.starts_with(&format!(
                "<div>{title}</div><details class=\"fold\"><summary>4 unchanged paragraphs</summary>"
            )),
            "{}",
            comparison.html
        );
    }
}

#[test]
fn an_atx_title_indented_up_to_three_spaces_or_followed_by_a_tab_stays_outside_the_fold() {
    for title in ["   # Notes", " # Notes", "#\tNotes"] {
        let comparison = titled(title);
        assert!(
            comparison.html.starts_with(&format!(
                "<div>{title}</div><details class=\"fold\"><summary>4 unchanged paragraphs</summary>"
            )),
            "{}",
            comparison.html
        );
    }
    let code = titled("    # Notes");
    assert!(
        code.html
            .starts_with("<details class=\"fold\"><summary>5 unchanged paragraphs</summary>"),
        "{}",
        code.html
    );
}

mod whitespace;
