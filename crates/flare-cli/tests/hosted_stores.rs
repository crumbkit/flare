//! The built `flare serve` with a hosted config whose `stores` name a table
//! and a bucket, run against DynamoDB Local and SeaweedFS stand-ins: a
//! person signs in through `flare login`, shares a file with `flare share`,
//! and reads it back over the API and through `flare shares`. Another test
//! shares a Markdown file with an image and reads the image back from the
//! file route. The tests read the table and the bucket directly to show
//! that the stores were reached. Every `flare serve` here runs in a
//! directory that holds no board, with no board program on its `PATH` and
//! `FLARE_BOARD` unset, which shows that a hosted site needs neither.
//!
//! The flare command's build holds no `testing` feature. The stand-ins are
//! reached through the AWS SDK's own environment variables, which the
//! shipped `Stores::connect` reads, and the fake sign-in provider serves
//! TLS with a certificate authority that the test generates and gives to
//! the children in `SSL_CERT_FILE`. rustls-platform-verifier reads that
//! variable on Linux only, so the tests that start `flare serve` run on
//! Linux and pass with a message elsewhere, because a hosted site connects
//! its sign-in before it checks its stores. That includes the tests of a
//! start whose `hosted.teams` changed, in `hosted_stores/teams.rs`. The
//! tests of `flare files sweep`, in `hosted_stores/files.rs`, start no
//! server and run on every system, as do the tests of `flare people
//! sign-out`, in `hosted_stores/people.rs`.
//!
//! The tests of `flare delete --config`, in `hosted_stores/delete.rs`,
//! start no server and run on every system.
//!
//! `hosted_stores/access.rs` runs a request for access through the
//! no-access page on a config with `hosted.no_access = "ask_owner"`.
//!
//! `hosted_stores/scripts.rs` shows that the program holds the pages'
//! browser scripts, in Chromium when `FLARE_PROGRAM_JOURNEY` names
//! `ui/flare`.
//!
//! The tests need `FLARE_TEST_DYNAMODB` and `FLARE_TEST_S3`, as flare-aws's
//! tests do, and fail naming the one that is unset.
#![cfg(test)]
#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "BASE-5: test code"))]

#[cfg(target_os = "linux")]
#[path = "support/api.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the fake Keychain is test support, and this test uses part of it"
)]
pub mod api;
#[cfg(target_os = "linux")]
#[path = "support/hosted.rs"]
#[expect(
    clippy::disallowed_types,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the hosted rig is test support, and it owns the server and login children it starts and kills them on drop"
)]
pub mod hosted;
#[path = "support/scratch.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::new_without_default,
    reason = "the scratch directory is shared test support, and these tests use part of it"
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
#[path = "../../flare-aws/tests/support/stand_in_raw.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the stand-in support is flare-aws's, and this test uses part of it"
)]
pub mod stand_in;
#[cfg(target_os = "linux")]
#[path = "../../flare-server/tests/support/tls_front.rs"]
#[expect(
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    reason = "the TLS front is flare-server's test support, and it panics on a broken fixture"
)]
pub mod tls_front;
#[cfg(target_os = "linux")]
#[path = "support/tls_provider.rs"]
#[expect(
    clippy::missing_panics_doc,
    reason = "the TLS provider is test support"
)]
pub mod tls_provider;
#[cfg(unix)]
#[path = "support/view_token.rs"]
pub mod view_token;

#[cfg(target_os = "linux")]
#[path = "hosted_stores/access.rs"]
mod access;
#[path = "hosted_stores/delete.rs"]
mod delete;
#[path = "hosted_stores/files.rs"]
mod files;
#[cfg(target_os = "linux")]
#[path = "hosted_stores/logout.rs"]
mod logout;
#[path = "hosted_stores/people.rs"]
mod people;
#[cfg(unix)]
#[path = "hosted_stores/printed.rs"]
mod printed;
#[cfg(target_os = "linux")]
#[path = "hosted_stores/scripts.rs"]
mod scripts;
#[cfg(target_os = "linux")]
#[path = "hosted_stores/teams.rs"]
mod teams;

#[cfg(target_os = "linux")]
mod linux {
    use crate::api::Fakes as _;
    use crate::hosted::{Made, Rig, kinds, told};
    use crate::run::write;
    use crate::stand_in::{dynamodb_client, s3_client};
    use crate::tls_provider::EMAIL;
    use reqwest::Client;
    use serde_json::Value;

    const TEXT: &str = "# Review\n\nThe hosted stores hold this text.\n";

    #[test]
    fn flare_serve_shares_and_reads_back_through_the_table_and_the_bucket_its_config_names() {
        let rig = Rig::new(Made::Both);
        let _server = rig.serve();

        let login = rig.login();
        login.assert_ok();
        assert!(login.stdout.contains(EMAIL), "{}", login.all());
        let item = rig.home.keychain_item().expect("the login saved a token");
        let (origin, token) = item.split_once(' ').unwrap();
        assert_eq!(origin, rig.origin());

        let file = rig.home.path().join("review.md");
        write(&file, TEXT);
        let shared = rig.home.sharing(&[
            "share",
            file.to_str().unwrap(),
            "--with",
            "bob@example.com",
            "--json",
        ]);
        shared.assert_ok();
        let shared: Value = serde_json::from_str(shared.stdout.trim()).unwrap();
        let id = shared["data"]["id"]
            .as_str()
            .expect("a share id")
            .to_owned();
        assert_eq!(shared["data"]["granted"][0], "bob@example.com", "{shared}");

        let opened: Value = rig.runtime.block_on(async {
            let response = rig
                .get(
                    &Client::new(),
                    &format!("/api/shares/{id}"),
                    Some(("authorization", &format!("Bearer {token}"))),
                )
                .await
                .unwrap();
            assert!(response.status().is_success(), "{}", told(&response));
            serde_json::from_str(&response.text().await.unwrap()).unwrap()
        });
        assert_eq!(opened["content"], TEXT, "{opened}");

        let listed = rig.home.sharing(&["shares", "--json"]);
        listed.assert_ok();
        assert!(listed.stdout.contains(&id), "{}", listed.all());

        // The table holds the token, the share and its grants, and the
        // shared text. A share without images keeps no file in the bucket.
        rig.runtime.block_on(async {
            let table = dynamodb_client()
                .scan()
                .table_name(&rig.table)
                .send()
                .await
                .unwrap();
            assert!(table.count() >= 3, "{}", kinds(table.items()));
            assert!(
                table
                    .items()
                    .iter()
                    .flat_map(|item| item.values())
                    .filter_map(|value| value.as_s().ok())
                    .any(|text| text.contains("The hosted stores hold this text.")),
                "no item holds the shared text: {}",
                kinds(table.items())
            );
        });
    }

    #[test]
    fn a_failure_message_names_each_items_kind_and_no_value() {
        use aws_sdk_dynamodb::types::AttributeValue;
        use std::collections::HashMap;
        let item = |pk: &str| {
            HashMap::from([
                ("pk".to_owned(), AttributeValue::S(pk.to_owned())),
                ("key".to_owned(), AttributeValue::S("5e5e5e".to_owned())),
            ])
        };
        let told = kinds(&[item("SESS#5e5e5e"), item("SHARE#0a0a"), item("SEALING")]);
        assert_eq!(told, "3 items: SESS, SHARE, an item without a kind");
    }

    /// A 1-by-1 PNG, which the server decodes.
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    #[test]
    fn flare_serve_keeps_a_shared_documents_image_in_the_bucket_its_config_names_and_serves_it() {
        use base64::Engine as _;
        use std::io::Write as _;

        let rig = Rig::new(Made::Both);
        let _server = rig.serve();
        rig.login().assert_ok();
        let item = rig.home.keychain_item().expect("the login saved a token");
        let (_, token) = item.split_once(' ').unwrap();

        let file = rig.home.path().join("chart.md");
        write(&file, "# Chart\n\n![chart](chart.png)\n");
        let png = base64::engine::general_purpose::STANDARD
            .decode(PNG)
            .unwrap();
        let mut image = std::fs::File::create(rig.home.path().join("chart.png")).unwrap();
        image.write_all(&png).unwrap();
        let shared = rig
            .home
            .sharing(&["share", file.to_str().unwrap(), "--json"]);
        shared.assert_ok();
        let shared: Value = serde_json::from_str(shared.stdout.trim()).unwrap();
        let id = shared["data"]["id"]
            .as_str()
            .expect("a share id")
            .to_owned();

        rig.runtime.block_on(async {
            let listed = s3_client()
                .list_objects_v2()
                .bucket(&rig.bucket)
                .prefix(format!("files/{id}/"))
                .send()
                .await
                .unwrap();
            let keys: Vec<&str> = listed
                .contents()
                .iter()
                .filter_map(|object| object.key())
                .collect();
            assert_eq!(keys.len(), 1, "the bucket holds {} files", keys.len());
            let file_id = keys[0].rsplit('/').next().unwrap();
            let response = rig
                .get(
                    &Client::new(),
                    &format!("/api/shares/{id}/versions/1/files/{file_id}"),
                    Some(("authorization", &format!("Bearer {token}"))),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), 200, "{}", told(&response));
            assert_eq!(
                response.headers()["content-type"].to_str().unwrap(),
                "image/png"
            );
            assert_eq!(response.bytes().await.unwrap().as_ref(), png.as_slice());
        });
    }

    #[test]
    fn flare_serve_refuses_to_start_when_the_table_does_not_exist() {
        let rig = Rig::new(Made::Neither);
        rig.serve_to_end()
            .assert_failed("flare::stores::unavailable");
    }

    #[test]
    fn flare_serve_refuses_to_start_when_the_bucket_does_not_exist() {
        let rig = Rig::new(Made::TableOnly);
        rig.serve_to_end()
            .assert_failed("flare::stores::unavailable");
    }

    #[test]
    fn a_hosted_site_starts_without_a_board_or_a_board_program() {
        let rig = Rig::new(Made::Both);
        let stopped = rig.serve_with(&["--json"]).stop();
        assert_eq!(
            stopped.code,
            Some(0),
            "flare serve did not exit 0 after SIGTERM"
        );
        let document: Value =
            serde_json::from_str(stopped.document.trim()).expect("a flare/serve/v1 document");
        assert_eq!(document["schema"], "flare/serve/v1", "another schema");
        assert_eq!(document["data"]["stopped"], "shutdown", "another stop");
        assert!(
            document["data"].get("board").is_none(),
            "the hosted document names a board"
        );
        assert!(
            !stopped.log.contains("--board"),
            "the log warns of board flags that were not given"
        );
    }

    #[test]
    fn a_hosted_site_stopped_by_ctrl_c_exits_130_says_it_was_interrupted_and_writes_one_usage_line()
    {
        let rig = Rig::new(Made::Both);
        let stopped = rig.serve_with(&["--json"]).stop_with("INT");
        assert_eq!(
            stopped.code,
            Some(130),
            "flare serve did not exit 130 after SIGINT"
        );
        let document: Value =
            serde_json::from_str(stopped.document.trim()).expect("a flare/serve/v1 document");
        assert_eq!(document["data"]["stopped"], "interrupted", "another stop");
        assert_eq!(
            rig.home.usage_lines(),
            1,
            "flare serve did not write exactly one usage line"
        );
    }

    #[test]
    fn a_hosted_site_ignores_flare_board() {
        let rig = Rig::new(Made::Both);
        let stopped = rig
            .serve_where(&[], &[("FLARE_BOARD", "/nonexistent")])
            .stop();
        assert_eq!(
            stopped.code,
            Some(0),
            "flare serve did not exit 0 after SIGTERM"
        );
        assert!(
            !stopped.log.contains("/nonexistent"),
            "the log names the path in FLARE_BOARD"
        );
    }

    /// Starts `flare serve`, which answers `/up` at least once, asks for
    /// `/up` once more, stops it with SIGTERM and returns its log.
    fn served_log(rig: &Rig) -> String {
        let server = rig.serve();
        rig.runtime.block_on(async {
            let response = rig.get(&Client::new(), "/up", None).await.unwrap();
            assert!(response.status().is_success(), "{}", told(&response));
        });
        let stopped = server.stop();
        assert_eq!(
            stopped.code,
            Some(0),
            "flare serve did not exit 0 after SIGTERM"
        );
        stopped.log
    }

    #[test]
    fn serve_with_log_metrics_writes_bare_emf_lines_that_flare_metrics_totals_and_without_it_writes_none()
     {
        let rig = Rig::new(Made::Both);
        let off = served_log(&rig);
        let served = |log: &str| log.lines().filter(|line| line.contains(" served ")).count();
        assert!(
            served(&off) > 0,
            "the log without metrics has no served line"
        );
        assert!(
            !off.contains("_aws"),
            "the log without metrics has a metric line"
        );
        for line in off.lines().filter(|line| line.contains(" served ")) {
            assert!(
                line.contains("  INFO served request="),
                "a served line is not an INFO line"
            );
        }

        rig.configure_with("", r#""log":{"metrics":true},"#);
        let on = served_log(&rig);
        let requests = served(&on);
        assert!(requests > 0, "the log with metrics has no served line");
        let metric_lines: Vec<&str> = on.lines().filter(|line| line.contains("_aws")).collect();
        assert_eq!(
            metric_lines.len(),
            requests,
            "the metric lines do not match the served lines"
        );
        for line in &metric_lines {
            assert!(
                line.starts_with('{') && line.ends_with('}'),
                "a metric line is not bare JSON"
            );
            assert!(
                serde_json::from_str::<Value>(line).is_ok(),
                "a metric line is not JSON"
            );
        }
        let log = rig.home.path().join("served.log");
        write(&log, &on);
        let totalled = rig.home.run(&["metrics", log.to_str().unwrap(), "--json"]);
        totalled.assert_ok();
        let read: Value = serde_json::from_str(totalled.stdout.trim()).unwrap();
        let totals: Vec<(String, u64)> = read["summary"]["totals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|total| {
                (
                    total["metric"].as_str().unwrap().to_owned(),
                    total["count"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            totals,
            [("Requests".to_owned(), u64::try_from(requests).unwrap())]
        );
        assert_eq!(
            read["summary"]["skipped"].as_u64().unwrap(),
            u64::try_from(on.lines().count() - requests).unwrap()
        );
    }

    #[test]
    fn serve_refuses_a_port_that_another_program_holds() {
        let rig = Rig::new(Made::Both);
        let held = std::net::TcpListener::bind(("127.0.0.1", rig.port)).unwrap();
        let ran = rig.serve_to_end_with(&["--json"]);
        ran.assert_failed("flare::server::port_in_use");
        let printed: Value = serde_json::from_str(&ran.stdout).unwrap();
        assert_eq!(
            printed["recovery"],
            serde_json::json!({
                "kind": "after",
                "repair": format!(
                    "stop the program that holds port {}, which hosted.listen in the config names",
                    rig.port
                ),
                "then": {"kind": "run", "call": "flare serve"},
            }),
            "the recovery is not to free the port and run flare serve again"
        );
        drop(held);
    }
}

#[cfg(not(target_os = "linux"))]
#[test]
fn the_hosted_stores_tests_that_sign_in_run_on_linux_only() {
    // rustls-platform-verifier trusts extra roots through SSL_CERT_FILE only
    // on Linux; macOS and Windows read their system stores, and trusting the
    // test's CA there would change the person's machine. CI on Linux carries
    // these tests, and a developer on another system can run them in a Linux
    // container.
    eprintln!(
        "the hosted_stores tests that sign in run on Linux only: the TLS provider is trusted \
             through SSL_CERT_FILE, which rustls-platform-verifier reads on Linux; run them in a \
             Linux container"
    );
}
