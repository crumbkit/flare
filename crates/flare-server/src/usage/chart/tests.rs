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
    assert!(chart.contains("y=\"186.0\" class=\"lab s1t\">Documents shared, 0"));
    assert!(chart.contains("y=\"168.0\" class=\"lab s2t\">People who shared, 0"));
}
