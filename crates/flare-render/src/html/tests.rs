//! Unit tests of escaping and the stylesheet.

use super::*;

#[test]
fn text_escapes_the_five_characters_that_can_end_text_or_a_quoted_value() {
    assert_eq!(
        Html::text(r#"a&b<c>d"e'f"#).as_str(),
        "a&amp;b&lt;c&gt;d&quot;e&#39;f"
    );
}

#[test]
fn text_leaves_every_other_character_as_it_is() {
    let text = "plain text, `=/ é 漢字 {{x}}";
    assert_eq!(Html::text(text).as_str(), text);
}

#[test]
fn text_turns_nul_into_the_replacement_character() {
    assert_eq!(Html::text("a\0b").as_str(), "a\u{FFFD}b");
}

#[test]
fn the_stylesheet_holds_no_less_than_sign_and_no_outside_url() {
    let css = stylesheet();
    assert!(!css.contains('<'));
    assert!(!css.contains("url("));
    assert!(!css.contains("@import"));
    assert!(!css.contains("//"));
}

#[test]
fn each_token_that_a_rule_uses_is_set_in_the_stylesheet() {
    let css = stylesheet();
    let used: Vec<&str> = css
        .split("var(")
        .skip(1)
        .filter_map(|rest| rest.split([',', ')']).next())
        // Shiki writes this one on each coloured span.
        .filter(|token| *token != "--shiki-dark")
        .collect();
    assert!(used.contains(&"--accent"), "{used:?}");
    for token in used {
        assert!(css.contains(&format!("{token}: ")), "{token} is not set");
    }
}

#[test]
fn the_stylesheet_styles_each_class_that_flares_own_pages_write() {
    let css = stylesheet();
    for class in [".field", ".hint", ".btn", ".msg", ".prose-board"] {
        assert!(css.contains(class), "{class}");
    }
}

#[test]
fn the_stylesheet_has_the_mockup_tokens_for_light_and_dark() {
    let css = stylesheet();
    let (light, dark) = css
        .split_once("@media (prefers-color-scheme: dark)")
        .unwrap();
    for token in [
        "--canvas:",
        "--app:",
        "--surface-2:",
        "--card:",
        "--line:",
        "--fg:",
        "--muted:",
        "--accent:",
        "--accent-tint:",
        "--accent-ink:",
    ] {
        assert!(light.contains(token), "light {token}");
        assert!(dark.contains(token), "dark {token}");
    }
    assert!(light.contains("--fg: oklch(18% .015 240)"));
    assert!(dark.contains("--fg: oklch(93% .008 240)"));
}

#[test]
fn the_stylesheet_styles_the_reading_page_article() {
    let css = stylesheet();
    for class in [
        ".doc",
        ".scroll",
        ".code-head",
        ".text-btn",
        ".diagram-source",
        ".diagram-error",
        ".dg",
        ".limu-flowchart-cluster",
        "figcaption",
        "--shiki-dark",
    ] {
        assert!(css.contains(class), "{class}");
    }
}

#[test]
fn the_stylesheet_keeps_no_rule_for_mermaids_two_drawings() {
    let css = stylesheet();
    for gone in [".mm", "--show-light", "--show-dark"] {
        assert!(!css.contains(gone), "{gone}");
    }
}

/// The declarations of the first rule that `opener` starts in `css`.
fn rule_after<'a>(css: &'a str, opener: &str) -> &'a str {
    let (_, rest) = css
        .split_once(opener)
        .unwrap_or_else(|| panic!("no rule {opener}"));
    rest.split_once('}').unwrap().0.trim()
}

#[test]
fn a_page_marked_dark_takes_the_same_dark_tokens_as_a_dark_system_unless_it_is_marked_light() {
    let css = stylesheet();
    let system = rule_after(
        css,
        "@media (prefers-color-scheme: dark) {\n  :root:not([data-theme=\"light\"]) {",
    );
    let chosen = rule_after(css, "\n:root[data-theme=\"dark\"] {");
    assert!(system.contains("--fg: oklch(93% .008 240)"), "{system}");
    let lines = |block: &str| -> Vec<String> {
        block
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && *line != "color-scheme: dark;")
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        lines(chosen),
        lines(system),
        "the chosen dark tokens differ from the system's"
    );
    assert!(chosen.contains("color-scheme: dark;"));
    assert!(rule_after(css, "\n:root[data-theme=\"light\"] {").contains("color-scheme: light;"));
}

#[test]
fn shikis_dark_colours_follow_a_dark_system_unless_marked_light_and_a_page_marked_dark() {
    let css = stylesheet();
    assert!(css.contains(
        "@media (prefers-color-scheme: dark) {\n  :root:not([data-theme=\"light\"]) .code .shiki, :root:not([data-theme=\"light\"]) .code .shiki span { color: var(--shiki-dark) !important; }\n}"
    ));
    assert!(css.contains(
        ":root[data-theme=\"dark\"] .code .shiki, :root[data-theme=\"dark\"] .code .shiki span { color: var(--shiki-dark) !important; }"
    ));
    assert!(!css.contains("  .code .shiki, .code .shiki span"));
}
