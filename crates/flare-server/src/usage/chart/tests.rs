use super::{axis, svg};
use flare_core::{Timestamp, WeekCount};

fn weeks(documents: &[u64], sharers: &[u64]) -> Vec<WeekCount> {
    documents
        .iter()
        .zip(sharers)
        .enumerate()
        .map(|(index, (documents, sharers))| WeekCount {
            start: Timestamp::from_secs(1_789_344_000 + 604_800 * index as u64),
            documents: *documents,
            sharers: *sharers,
        })
        .collect()
}

#[test]
fn the_axis_tops_at_a_round_number_with_at_most_five_gridlines() {
    assert_eq!(axis(14), (16, 4));
    assert_eq!(axis(0), (4, 4));
    assert_eq!(axis(1), (1, 1));
    assert_eq!(axis(37), (40, 10));
    assert_eq!(axis(2_100), (3_000, 1_000));
}

#[test]
fn the_chart_of_the_mockup_draws_its_lines_and_labels_at_the_ends() {
    let chart = svg(&weeks(
        &[4, 6, 5, 9, 7, 11, 8, 12, 10, 14, 9, 13],
        &[3, 4, 4, 6, 5, 7, 5, 8, 7, 9, 6, 8],
    ));
    assert!(chart.contains("points=\"34.0,139.5 75.5,118.2"));
    assert!(chart.contains("490.0,43.9\" class=\"s1\""));
    assert!(chart.contains(">Documents shared, 13</text>"));
    assert!(chart.contains(">People who shared, 8</text>"));
    for label in ["14 Sep", "12 Oct", "9 Nov", "30 Nov"] {
        assert!(chart.contains(&format!(">{label}</text>")), "{label}");
    }
    assert_eq!(chart.matches("class=\"grid\"").count(), 5);
}

#[test]
fn flat_lines_at_zero_keep_their_labels_apart() {
    let chart = svg(&weeks(&[0; 12], &[0; 12]));
    assert!(chart.contains("y=\"186.0\" class=\"line-end s1t\">Documents shared, 0"));
    assert!(chart.contains("y=\"168.0\" class=\"line-end s2t\">People who shared, 0"));
}

#[test]
fn the_line_end_labels_carry_a_class_that_the_shared_stylesheet_does_not_style() {
    let chart = svg(&weeks(&[13; 12], &[8; 12]));
    assert!(!chart.contains("class=\"lab"), "{chart}");
    assert!(chart.contains("class=\"line-end s1t\">Documents shared, 13</text>"));
    assert!(chart.contains("class=\"line-end s2t\">People who shared, 8</text>"));
}

#[test]
fn the_view_box_leaves_room_for_a_label_of_twenty_five_characters_after_the_last_week() {
    // A label is set at 12 px, and the widest common sans faces draw about
    // 7 px a character, so "Documents shared, 999,999" needs about 175 units.
    let chart = svg(&weeks(&[999_999; 12], &[999_999; 12]));
    let width: f64 = chart
        .split("viewBox=\"0 0 ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    let label_x: f64 = chart
        .split("<text x=\"")
        .filter_map(|rest| rest.split_once("\" y=\""))
        .find(|(_, after)| after.contains("class=\"line-end s1t\""))
        .map(|(x, _)| x.parse().unwrap())
        .unwrap();
    assert!(width - label_x >= 25.0 * 7.0, "{width} {label_x}");
}
