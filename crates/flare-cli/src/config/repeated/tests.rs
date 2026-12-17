use super::{Walked, walk};

fn repeated(text: &str) -> (String, usize) {
    match walk(text) {
        Err(Walked::Repeated { key, line }) => (key, line),
        other => panic!("{text} gave {other:?}"),
    }
}

#[test]
fn a_key_given_twice_is_found_at_every_depth_with_its_place() {
    assert_eq!(repeated(r#"{"a":1,"a":2}"#).0, "a");
    assert_eq!(repeated(r#"{"a":{"b":{"c":1,"c":1}}}"#).0, "a.b.c");
    assert_eq!(repeated(r#"{"a":[{"b":1},{"b":1,"b":2}]}"#).0, "a[1].b");
    assert_eq!(repeated(r#"{"a":[[{"b":1,"b":2}]]}"#).0, "a[0][0].b");
}

#[test]
fn a_key_that_is_not_plain_is_quoted_with_its_characters_escaped() {
    assert_eq!(repeated(r#"{"a":{"x.y":1,"x.y":2}}"#).0, r#"a["x.y"]"#);
    assert_eq!(
        repeated("{\"a\":{\"\\u001b[31m\":1,\"\\u001b[31m\":2}}").0,
        r#"a["\u{1b}[31m"]"#
    );
}

#[test]
fn the_line_is_the_line_of_the_second_key() {
    let text = "{\n  \"admit\": 1,\n  \"other\": 2,\n  \"admit\": 3\n}";
    assert_eq!(repeated(text), ("admit".to_owned(), 4));
}

#[test]
fn equal_keys_in_separate_objects_are_not_repeated() {
    assert!(walk(r#"{"a":{"k":1},"b":{"k":1},"c":[{"k":1},{"k":2}]}"#).is_ok());
}

#[test]
fn text_that_is_not_json_is_found_with_its_line_and_column() {
    for text in ["{ not json", "{} {}", "{\"a\":1,}", ""] {
        assert!(
            matches!(walk(text), Err(Walked::NotJson { line: 1, .. })),
            "{text}"
        );
    }
}
