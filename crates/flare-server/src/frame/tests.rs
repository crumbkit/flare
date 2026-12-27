//! The frame of an uploaded page and its caption.

use super::*;

#[test]
fn the_caption_names_the_version_and_its_date_as_a_time_element() {
    let frame = uploaded("https://content.example/v/t", 3, 1_795_303_800);
    assert!(
        frame.contains("<span>Version 3, <time datetime=\"2026-11-21T23:30:00Z\" data-form=\"short\">21 Nov 2026</time></span>"),
        "{frame}"
    );
    assert!(
        frame.contains("src=\"https://content.example/v/t\""),
        "{frame}"
    );
}

#[test]
fn the_frame_escapes_its_source() {
    let frame = uploaded("https://content.example/v/\"><script>", 1, 0);
    assert!(!frame.contains("\"><script>"), "{frame}");
}
