//! Unit tests of the image checks that `flare share` runs before any
//! request.

use super::*;
use crumbkit::Failure as _;
use flare_core::ImagePath;
use std::io::Write as _;

/// A new folder for one test.
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("flare-images-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a GIF of `length` bytes at `path`.
fn gif(path: &Path, length: usize) {
    let mut bytes = b"GIF89a".to_vec();
    bytes.resize(length, 0);
    std::fs::File::create(path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}

#[test]
fn the_command_and_the_server_share_one_image_limit() {
    let dir = folder("limit");
    let file = dir.join("doc.md");
    gif(&dir.join("a.gif"), flare_core::MAX_IMAGE_BYTES);
    let read = images(&file, Format::Markdown, "![a](a.gif)\n").unwrap();
    assert_eq!(read[0].bytes().len(), flare_core::MAX_IMAGE_BYTES);
    gif(&dir.join("a.gif"), flare_core::MAX_IMAGE_BYTES + 1);
    let Err(refused) = images(&file, Format::Markdown, "![a](a.gif)\n") else {
        panic!("an image one byte over the limit was read");
    };
    assert_eq!(refused.code().as_str(), "flare::images::too_large");
    let names: Vec<_> = refused.fields().iter().map(|field| field.name()).collect();
    assert_eq!(names, ["image"]);
}

#[test]
fn each_image_refusal_before_any_request_names_the_image_in_a_field() {
    let dir = folder("fields");
    let file = dir.join("doc.md");
    std::fs::write(dir.join("text.png"), "text").unwrap();
    for (markdown, image) in [
        ("![a](<my chart.png>)\n", "my chart.png"),
        ("![a](./text.png)\n", "./text.png"),
        ("![a](text.png)\n", "text.png"),
    ] {
        let Err(refused) = images(&file, Format::Markdown, markdown) else {
            panic!("{markdown} was read");
        };
        let fields = refused.fields();
        let image_field = fields.iter().find(|field| field.name() == "image");
        assert_eq!(
            image_field.map(|field| field.value()),
            Some(&crumbkit::FieldValue::from(image)),
            "{markdown}"
        );
    }
}

/// An image that grows past the limit while it is read is refused in one
/// sentence that names it and the limit. The image is a FIFO, whose length
/// on disk is 0, so only the bounded read can refuse it; a writer feeds it
/// one byte more than the limit.
#[test]
fn an_image_that_grows_past_the_limit_is_refused_in_one_sentence() {
    let dir = folder("grows");
    let file = dir.join("doc.md");
    let fifo = dir.join("a.gif");
    let _ = std::fs::remove_file(&fifo);
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let writer = {
        let fifo = fifo.clone();
        std::thread::spawn(move || {
            let mut bytes = b"GIF89a".to_vec();
            bytes.resize(flare_core::MAX_IMAGE_BYTES + 1, 0);
            let mut out = std::fs::OpenOptions::new().write(true).open(fifo).unwrap();
            // The reader stops at one byte over the limit and closes the
            // FIFO, so the end of this write may fail.
            let _ = out.write_all(&bytes);
        })
    };
    let Err(refused) = images(&file, Format::Markdown, "![a](a.gif)\n") else {
        panic!("an image that grew past the limit was read");
    };
    writer.join().unwrap();
    std::fs::remove_file(&fifo).unwrap();
    assert_eq!(refused.code().as_str(), "flare::images::too_large");
    assert!(
        refused
            .to_string()
            .contains("the image a.gif is longer than 5242880 bytes"),
        "{refused}"
    );
}

#[test]
fn an_image_the_command_reads_carries_its_parsed_path() {
    let dir = folder("parsed");
    std::fs::create_dir_all(dir.join("img")).unwrap();
    gif(&dir.join("img/a.gif"), 16);
    let read = images(&dir.join("doc.md"), Format::Markdown, "![a](img/a.gif)\n").unwrap();
    let [LocalPart::Image { path, bytes }] = read.as_slice() else {
        panic!("the document's one image was not read as one image part");
    };
    assert_eq!(*path, ImagePath::try_from("img/a.gif").unwrap());
    assert_eq!(bytes.len(), 16);
}

#[test]
fn an_image_outside_the_folder_written_with_dot_dot_is_refused_as_outside_not_as_a_bad_path() {
    let dir = folder("outside");
    std::fs::create_dir_all(dir.join("doc")).unwrap();
    gif(&dir.join("above.gif"), 16);
    let Err(refused) = images(
        &dir.join("doc").join("doc.md"),
        Format::Markdown,
        "![a](../above.gif)\n",
    ) else {
        panic!("an image above the document's folder was read");
    };
    assert_eq!(refused.code().as_str(), "flare::images::outside_folder");
}

#[test]
fn a_dot_slash_path_inside_the_folder_is_refused_as_a_bad_path() {
    let dir = folder("dot-slash");
    gif(&dir.join("a.gif"), 16);
    let file = dir.join("doc.md");
    let Err(refused) = images(&file, Format::Markdown, "![a](./a.gif)\n") else {
        panic!("an image written with ./ was read");
    };
    assert_eq!(refused.code().as_str(), "flare::images::bad_path");
    assert!(images(&file, Format::Markdown, "![a](a.gif)\n").is_ok());
}
