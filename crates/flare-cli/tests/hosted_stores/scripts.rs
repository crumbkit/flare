//! The browser scripts that the program holds, on the built `flare serve`
//! as a hosted site with the DynamoDB and S3 stand-ins. The Release workflow
//! runs this test on the program it unpacked from a release archive, which
//! `FLARE_TEST_PROGRAM` names. The `flare` that Cargo builds for this test
//! there holds no script, because that job never builds the bundle, so the
//! journey passes only on the program from the archive.

use crate::hosted::{ASKER, Rig, told};
use crate::run::write;
use crate::tls_provider::EMAIL;
use reqwest::Client;
use reqwest::header::COOKIE;
use serde_json::Value;

const TITLE: &str = "Ferry notice";

/// `FLARE_PROGRAM_JOURNEY` names the `ui/flare` directory; with it unset the
/// test only checks that the pages hold the places the scripts draw in.
#[test]
fn a_browser_draws_comments_an_inbox_row_and_the_share_dialog_from_the_programs_scripts() {
    let rig = Rig::behind_tls();
    let _server = rig.serve();
    rig.login().assert_ok();
    let file = rig.home.path().join("notice.md");
    write(&file, &format!("# {TITLE}\n\nThe noon sailing holds.\n"));
    let shared = rig.sharing(&["share", file.to_str().unwrap(), "--with", ASKER, "--json"]);
    shared.assert_ok();
    let shared: Value = serde_json::from_str(shared.stdout.trim()).unwrap();
    let id = shared["data"]["id"].as_str().expect("a share id");

    let (owner, reader) = rig.runtime.block_on(async {
        let target = format!("/s/{id}");
        let owner = rig.sign_in(EMAIL, &target).await;
        let reader = rig.sign_in(ASKER, "/inbox").await;
        for (target, session, place) in [
            (target.as_str(), &owner, "<section id=\"comments\""),
            ("/inbox", &reader, "id=\"inbox\""),
        ] {
            let response = rig
                .get(&Client::new(), target, Some((COOKIE.as_str(), session)))
                .await
                .unwrap();
            let said = told(&response);
            let page = response.text().await.unwrap();
            assert!(page.contains(place), "{said} has no {place}");
        }
        (owner, reader)
    });

    #[expect(
        clippy::disallowed_methods,
        reason = "the Release workflow names the ui/flare directory for the journey this test starts"
    )]
    let Some(ui) = std::env::var_os("FLARE_PROGRAM_JOURNEY") else {
        return;
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs Playwright, which drives a browser against this server, and waits for it to exit"
    )]
    let status = std::process::Command::new("pnpm")
        .args(["exec", "playwright", "test", "--project=light"])
        .arg("tests/acceptance/program.spec.ts")
        // Playwright empties its output folder when a run starts, so this
        // journey writes to its own and empties no other journey's.
        .args(["--output", "test-results/program"])
        .current_dir(ui)
        .env("FLARE_JOURNEY_ORIGIN", rig.public_origin())
        .env("FLARE_JOURNEY_COOKIE", &owner)
        .env("FLARE_JOURNEY_READER_COOKIE", &reader)
        .env("FLARE_JOURNEY_SHARE", id)
        .env("FLARE_JOURNEY_TITLE", TITLE)
        .status()
        .unwrap();
    assert!(status.success(), "the program journey failed: {status}");
}
