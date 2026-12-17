//! `flare share --dry-run --out`: it refuses a path that is the file being
//! shared or one of its images, however the path names that file, and it
//! says which file it wrote.
#![cfg(test)]

#[path = "../../flare-auth-loopback/tests/support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is flare-auth-loopback's test support, and these tests use part of it"
)]
pub mod loopback_scratch;
#[path = "support/run.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the run helper is test support, and each test file uses part of it"
)]
pub mod run;

use run::{Home, Ran, write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

/// The code of the refusal of an `--out` that is a shared file.
const SAME_FILE: &str = "flare::files::same_file";

const MARKDOWN: &str = "# Notes\n\nKeep this line.\n";
const HTML: &str = "<p>Keep this line.</p>\n";

/// A home with the folder `work`, which holds `notes.md` and `page.html`.
fn home() -> (Home, PathBuf) {
    let home = Home::new();
    let work = home.path().join("work");
    std::fs::create_dir(&work).unwrap();
    write(&work.join("notes.md"), MARKDOWN);
    write(&work.join("page.html"), HTML);
    (home, work)
}

/// A dry run of `file` with `--out out`, run in the folder `work`.
fn dry_run(home: &Home, work: &Path, file: &str, out: &str, extra: &[&str]) -> Ran {
    let mut args = vec!["share", file, "--dry-run", "--out", out];
    args.extend_from_slice(extra);
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home.command(&args).current_dir(work).output().unwrap();
    Ran::from(output)
}

/// Asserts that a dry run of `file` refuses `out` with a message that names
/// `out` and says that it is the shared file, and that both sources in
/// `work` still hold what they held.
fn refused(home: &Home, work: &Path, file: &str, out: &str) {
    let ran = dry_run(home, work, file, out, &[]);
    assert_sources(work, &ran);
    ran.assert_failed(SAME_FILE);
    let said = format!("{out} is the file being shared");
    assert!(ran.stderr.contains(&said), "{said}: {}", ran.all());
    assert!(
        ran.stderr
            .contains("a path that is not the file being shared"),
        "{}",
        ran.all()
    );
}

fn assert_sources(work: &Path, ran: &Ran) {
    for (name, text) in [("notes.md", MARKDOWN), ("page.html", HTML)] {
        let now = std::fs::read_to_string(work.join(name)).unwrap();
        assert_eq!(now, text, "{name}: {}", ran.all());
    }
}

#[test]
fn out_that_is_the_shared_file_by_the_same_relative_path_is_refused() {
    let (home, work) = home();
    refused(&home, &work, "notes.md", "notes.md");
    refused(&home, &work, "page.html", "page.html");
}

#[test]
fn out_that_is_the_shared_file_by_a_path_with_dots_is_refused() {
    let (home, work) = home();
    for (file, dotted, up) in [
        ("notes.md", "./notes.md", "../work/notes.md"),
        ("page.html", "./page.html", "../work/page.html"),
    ] {
        refused(&home, &work, file, dotted);
        refused(&home, &work, file, up);
    }
}

#[test]
fn out_that_is_the_shared_file_by_an_absolute_path_is_refused() {
    let (home, work) = home();
    for file in ["notes.md", "page.html"] {
        refused(&home, &work, file, work.join(file).to_str().unwrap());
    }
}

#[test]
fn out_that_is_a_symbolic_link_to_the_shared_file_is_refused_and_stays_a_link() {
    let (home, work) = home();
    for (file, link) in [("notes.md", "link.md"), ("page.html", "link.html")] {
        symlink(file, work.join(link)).unwrap();
        refused(&home, &work, file, link);
        let left = std::fs::read_link(work.join(link)).unwrap();
        assert_eq!(left, Path::new(file));
    }
}

#[test]
fn out_that_reaches_the_shared_file_through_a_linked_folder_is_refused() {
    let (home, work) = home();
    symlink(&work, home.path().join("other")).unwrap();
    for (file, out) in [
        ("notes.md", "../other/notes.md"),
        ("page.html", "../other/page.html"),
    ] {
        refused(&home, &work, file, out);
    }
}

#[test]
fn out_that_is_a_hard_link_to_the_shared_file_is_refused() {
    let (home, work) = home();
    for (file, link) in [("notes.md", "hard.md"), ("page.html", "hard.html")] {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test gives the shared file a second name"
        )]
        std::fs::hard_link(work.join(file), work.join(link)).unwrap();
        refused(&home, &work, file, link);
    }
}

/// On a disk that tells cases apart, the other spelling names another file,
/// so the dry run writes it.
#[test]
fn out_that_spells_the_shared_file_in_another_case_is_refused_where_it_is_the_same_file() {
    let (home, work) = home();
    for (file, spelled) in [("notes.md", "NOTES.md"), ("page.html", "PAGE.html")] {
        if work.join(spelled).exists() {
            refused(&home, &work, file, spelled);
        } else {
            let ran = dry_run(&home, &work, file, spelled, &[]);
            ran.assert_ok();
            assert_sources(&work, &ran);
        }
    }
}

#[test]
fn a_shared_file_that_is_a_link_is_kept_whether_out_names_the_link_or_its_file() {
    let (home, work) = home();
    for (file, link) in [("notes.md", "link.md"), ("page.html", "link.html")] {
        symlink(file, work.join(link)).unwrap();
        refused(&home, &work, link, file);
        refused(&home, &work, link, link);
        assert!(work.join(link).is_symlink());
    }
}

#[test]
fn out_that_is_the_shared_file_with_a_trailing_slash_is_refused() {
    let (home, work) = home();
    for (file, out) in [("notes.md", "notes.md/"), ("page.html", "page.html/")] {
        let ran = dry_run(&home, &work, file, out, &[]);
        assert_sources(&work, &ran);
        ran.assert_failed("flare::files::unwritable");
    }
}

#[test]
fn out_that_is_an_image_of_the_shared_document_is_refused_by_path_and_by_link() {
    let (home, work) = home();
    let png = b"\x89PNG\r\n\x1a\n and more bytes";
    std::fs::create_dir(work.join("img")).unwrap();
    let image = work.join("img").join("chart.png");
    #[expect(clippy::disallowed_methods, reason = "the test writes its image")]
    std::fs::write(&image, png).unwrap();
    write(&work.join("shown.md"), "# Chart\n\n![c](img/chart.png)\n");
    symlink("img/chart.png", work.join("link.png")).unwrap();
    for out in ["img/chart.png", "link.png"] {
        let ran = dry_run(&home, &work, "shown.md", out, &[]);
        assert_eq!(std::fs::read(&image).unwrap(), png, "{}", ran.all());
        ran.assert_failed(SAME_FILE);
        let said = format!("{out} is the image img/chart.png of the file being shared");
        assert!(ran.stderr.contains(&said), "{said}: {}", ran.all());
    }
    // The same document with another path is written.
    dry_run(&home, &work, "shown.md", "preview.html", &[]).assert_ok();
    assert!(work.join("preview.html").exists());
}

#[test]
fn out_that_is_the_shared_file_is_refused_for_an_update_too() {
    let (home, work) = home();
    let id = "3f9c0a17e2b44d6f8a1c5b7e9d20f4a6";
    for file in ["notes.md", "page.html"] {
        let ran = dry_run(&home, &work, file, file, &["--update", id]);
        assert_sources(&work, &ran);
        ran.assert_failed(SAME_FILE);
    }
}

#[test]
fn out_replaces_any_other_file_that_is_there_also_one_with_the_same_bytes() {
    let (home, work) = home();
    write(&work.join("preview.html"), "an earlier preview");
    write(&work.join("copy.html"), HTML);
    for _ in 0..2 {
        dry_run(&home, &work, "notes.md", "preview.html", &[]).assert_ok();
    }
    let preview = std::fs::read_to_string(work.join("preview.html")).unwrap();
    assert!(preview.contains("Keep this line."), "{preview}");
    assert!(!preview.contains("an earlier preview"), "{preview}");
    let ran = dry_run(&home, &work, "page.html", "copy.html", &[]);
    ran.assert_ok();
    assert_sources(&work, &ran);
}

#[test]
fn a_dry_run_that_wrote_a_file_names_it_and_does_not_say_that_nothing_changed() {
    let (home, work) = home();
    for (file, wrote) in [
        ("notes.md", "wrote the HTML to out.html"),
        ("page.html", "wrote the file to out.html"),
    ] {
        let ran = dry_run(&home, &work, file, "out.html", &[]);
        ran.assert_ok();
        assert!(ran.stdout.contains(wrote), "{}", ran.all());
        assert!(!ran.all().contains("nothing changed"), "{}", ran.all());
        assert!(
            ran.stderr.ends_with(
                "This was a dry run, so nothing was shared. The command wrote only the file named by --out.\n"
            ),
            "{}",
            ran.all()
        );
        let json = dry_run(&home, &work, file, "out.html", &["--json"]);
        json.assert_ok();
        let printed: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        assert_eq!(printed["dry_run"], true, "{}", json.all());
        assert!(printed["data"]["checks"].to_string().contains(wrote));
        assert_eq!(json.stderr, "");
    }
    // Without --out the dry run writes nothing, and says so.
    #[expect(clippy::disallowed_methods, reason = "the tests run the built binary")]
    let output = home
        .command(&["share", "notes.md", "--dry-run"])
        .current_dir(&work)
        .output()
        .unwrap();
    let ran = Ran::from(output);
    ran.assert_ok();
    assert!(ran.stderr.contains("so nothing changed."), "{}", ran.all());
}
