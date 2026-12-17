use super::ServerOrigin;

#[test]
fn an_origin_read_from_a_file_is_checked_and_written_back_as_text() {
    let read: ServerOrigin = serde_json::from_str("\"https://flare.example.org\"").unwrap();
    assert_eq!(read.as_str(), "https://flare.example.org");
    assert_eq!(
        serde_json::to_string(&read).unwrap(),
        "\"https://flare.example.org\""
    );
    for refused in [
        "\"http://flare.example.org\"",
        "\"https://user:pass@flare.example.org\"",
        "\"https://flare.example.org/path\"",
        "\"flare.example.org\"",
    ] {
        let error = serde_json::from_str::<ServerOrigin>(refused).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("the saved server is not an origin")
                && !error.to_string().contains("user:pass"),
            "{refused}: {error}"
        );
    }
}
