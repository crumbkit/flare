use super::refuses_content;

#[test]
fn the_refusals_of_a_records_content_are_the_ones_the_person_can_fix() {
    for code in [
        "board::record::invalid",
        "board::frontmatter::unsupported",
        "board::json::parse",
        "board::put::credential",
        "board::put::nul",
        "board::ref::malformed",
        "board::ref::wrong_type",
    ] {
        assert!(refuses_content(code), "{code}");
    }
    for code in [
        "board::put::unscanned",
        "board::put::locked",
        "board::put::failed",
        "board::ref::unreadable",
    ] {
        assert!(!refuses_content(code), "{code}");
    }
}
