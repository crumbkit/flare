//! Unit tests of the reading page's article.

use super::*;
use crate::markdown::{ShownImage, image_paths, unsendable_image_paths};
use flare_core::ImagePath;

/// The image path `text`, which the test knows `ImagePath` admits.
fn image_path(text: &str) -> ImagePath {
    ImagePath::try_from(text).unwrap()
}

fn article(markdown: &str) -> Result<Article, RenderError> {
    super::article(markdown, &ImageSources::none())
}

#[test]
fn an_article_with_code_needs_the_script() {
    let article = article("```rust\nfn x() {}\n```\n").unwrap();
    assert!(article.needs_script());
    assert!(article.html().as_str().contains("data-lang=\"rust\""));
}

#[test]
fn an_article_whose_only_block_is_a_diagram_draws_it_and_needs_no_script() {
    let article = article("```mermaid\npie\n  \"a\" : 1\n```\n").unwrap();
    assert!(!article.needs_script());
    let html = article.html().as_str();
    assert!(html.contains("data-diagram=\"drawn\""), "{html}");
    assert!(html.contains("<svg "), "{html}");
}

#[test]
fn an_article_of_prose_and_tables_needs_no_script() {
    let article = article("# Title\n\n| a |\n|---|\n| 1 |\n\nText.\n").unwrap();
    assert!(!article.needs_script());
}

#[test]
fn an_article_over_4_mib_is_refused() {
    let markdown = "<".repeat(MAX_OUTPUT_BYTES / 4 + 1);
    assert!(matches!(
        article(&markdown),
        Err(RenderError::TooLarge { .. })
    ));
}

#[test]
fn an_image_its_version_lists_shows_from_its_route_and_an_unlisted_one_shows_its_alt_text() {
    let sources = ImageSources::new([(
        image_path("img/chart.png"),
        "/api/shares/ab/versions/1/files/cd".to_owned(),
    )]);
    let markdown = "![The chart](img/chart.png) and ![Missing](img/gone.png) and ![Remote](https://x.example/a.png)\n";
    let html = super::article(markdown, &sources).unwrap();
    let html = html.html().as_str();
    assert!(
        html.contains("<img src=\"/api/shares/ab/versions/1/files/cd\" alt=\"The chart\">"),
        "{html}"
    );
    assert!(
        !html.contains("img/gone.png") && html.contains("Missing"),
        "{html}"
    );
    assert!(
        !html.contains("x.example") && html.contains("Remote"),
        "{html}"
    );
    assert_eq!(html.matches("<img").count(), 1, "{html}");
}

#[test]
fn an_article_with_no_listed_images_shows_every_image_as_its_alt_text() {
    let html = article("![A](a.png)\n").unwrap();
    assert!(
        !html.html().as_str().contains("<img"),
        "{}",
        html.html().as_str()
    );
    assert!(html.html().as_str().contains('A'));
}

#[test]
fn the_image_paths_of_a_document_are_its_relative_sources_in_order_each_once() {
    let markdown = "![a](img/a.png) ![b](https://x.example/b.png) ![c](c.gif)\n\n![a again](img/a.png) ![d](//host/d.png) ![e](data:image/png;base64,AA)\n";
    let shown = image_paths(markdown);
    let shown: Vec<&str> = shown.iter().map(ShownImage::as_str).collect();
    assert_eq!(shown, ["img/a.png", "c.gif"]);
    assert!(image_paths("No images.\n").is_empty());
}

#[test]
fn the_image_paths_of_a_document_are_parsed_paths_and_the_relative_text_a_path_refuses_in_order_each_once()
 {
    let markdown =
        "![a](img/a.png) ![b](./b.png) ![c](../c.png) ![d](/d.png) ![a again](img/a.png)\n";
    assert_eq!(
        image_paths(markdown),
        [
            ShownImage::Path(image_path("img/a.png")),
            ShownImage::Refused("./b.png".to_owned()),
            ShownImage::Refused("../c.png".to_owned()),
            ShownImage::Refused("/d.png".to_owned()),
        ]
    );
}

#[test]
fn the_image_paths_of_a_document_of_plain_paths_are_all_parsed_paths() {
    let markdown = "![a](img/a.png) ![b](b.gif)\n";
    assert_eq!(
        image_paths(markdown),
        [
            ShownImage::Path(image_path("img/a.png")),
            ShownImage::Path(image_path("b.gif")),
        ]
    );
}

#[test]
fn a_shown_image_that_a_path_refuses_gives_only_its_length_in_debug_output() {
    let shown = ShownImage::Refused("../secret-name.png".to_owned());
    assert_eq!(format!("{shown:?}"), "Refused(<18 bytes>)");
}

#[test]
fn a_local_looking_image_source_that_is_not_relative_is_listed_as_unsendable_and_others_are_not() {
    let markdown = "![a](<Screenshot 2026-11-25 at 10.00.00.png>) ![b](img/b.png) ![c](https://x.example/c.png) ![d](data:image/png;base64,AA) ![e](//host/e.png) ![f](<img\\f.png>)\n";
    assert_eq!(
        unsendable_image_paths(markdown),
        ["Screenshot 2026-11-25 at 10.00.00.png", "img\\f.png"]
    );
    assert!(unsendable_image_paths("![b](img/b.png)\n").is_empty());
}

/// Markdown that writes every element an article can hold, and raw HTML, a
/// link and a language that try to add others.
const EVERY_ELEMENT: &str = r#"# One

## Two

> Quote *em* **strong** ~~del~~ `code` [link](https://x.example "Title")
> <a@example.com> [run](javascript:alert(1)) ![Chart](a.png)

3. Three
   - [x] Done

---

| l | c | r | n |
|:--|:-:|--:|---|
| 1 | 2 | 3 | 4 |

Table 1. A table.

```rust" onclick="x
fn x() {}
```

Figure 1. A listing.

A hard\
break.

<script>alert(1)</script>

<iframe src="https://x.example"></iframe> <b onclick="x">bold</b>
"#;

#[test]
fn an_article_holds_only_the_elements_and_attributes_that_a_page_may_insert() {
    const PROSE: [&str; 33] = [
        "a",
        "blockquote",
        "br",
        "button",
        "code",
        "del",
        "div",
        "em",
        "figcaption",
        "figure",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "img",
        "li",
        "ol",
        "p",
        "pre",
        "span",
        "strong",
        "sub",
        "sup",
        "table",
        "tbody",
        "td",
        "th",
        "thead",
        "tr",
        "ul",
    ];
    const DRAWING: [&str; 14] = [
        "circle", "defs", "ellipse", "g", "line", "marker", "path", "polygon", "polyline", "rect",
        "style", "svg", "text", "tspan",
    ];
    // Every attribute that the input above makes the renderer and the
    // diagrams write. Other diagrams can write more, such as font-style for
    // an italic class member; an attribute this input newly writes fails
    // the test until it is read and added here.
    const ATTRIBUTES: [&str; 36] = [
        "alt",
        "aria-label",
        "aria-roledescription",
        "class",
        "d",
        "data-copy",
        "data-diagram",
        "data-id",
        "data-lang",
        "fill",
        "fill-opacity",
        "font-size",
        "font-weight",
        "height",
        "hidden",
        "href",
        "role",
        "rx",
        "src",
        "start",
        "stroke",
        "stroke-dasharray",
        "stroke-linecap",
        "stroke-linejoin",
        "stroke-width",
        "style",
        "tabindex",
        "text-anchor",
        "title",
        "type",
        "viewbox",
        "width",
        "x",
        "xml:space",
        "xmlns",
        "y",
    ];
    const LINKING: [&str; 2] = ["href", "src"];
    let mut markdown = EVERY_ELEMENT.to_owned();
    let diagrams = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/diagrams");
    for entry in std::fs::read_dir(diagrams).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "mmd") {
            let source = std::fs::read_to_string(path).unwrap();
            markdown.push_str(&format!("\n```mermaid\n{source}\n```\n"));
        }
    }
    let images = ImageSources::new([(
        image_path("a.png"),
        "/api/shares/a/versions/1/files/b".to_owned(),
    )]);
    let article = super::article(&markdown, &images).unwrap();
    let mut elements = std::collections::BTreeSet::new();
    let mut attributes = std::collections::BTreeSet::new();
    let mut addresses = Vec::new();
    for (name, held) in crate::test_support::start_tags(article.html().as_str()) {
        for (attribute, value) in held {
            if LINKING.iter().any(|linking| attribute.ends_with(linking)) {
                addresses.push(value);
            }
            attributes.insert(attribute);
        }
        elements.insert(name);
    }
    let other: Vec<_> = elements
        .iter()
        .filter(|name| !PROSE.contains(&name.as_str()) && !DRAWING.contains(&name.as_str()))
        .collect();
    assert!(other.is_empty(), "{other:?} of {elements:?}");
    let other: Vec<_> = attributes
        .iter()
        .filter(|name| !ATTRIBUTES.contains(&name.as_str()))
        .collect();
    assert!(other.is_empty(), "{other:?} of {attributes:?}");
    assert_eq!(
        addresses,
        [
            "https://x.example",
            "mailto:a@example.com",
            "/api/shares/a/versions/1/files/b"
        ]
    );
}
