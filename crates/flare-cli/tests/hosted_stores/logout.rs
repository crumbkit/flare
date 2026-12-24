//! `flare logout` on the built `flare serve` with the DynamoDB and S3
//! stand-ins, after the admit rule stops listing the token's owner: the
//! command revokes the token on the server, and the token stays refused
//! once the rule lists the owner again.

use crate::api::Fakes as _;
use crate::hosted::{ALLOW_LIST, Made, Rig};
use reqwest::Client;
use serde_json::Value;

/// An `oidc.admit` that lists only bea, so ada, who logs in, is left out.
const ONLY_BEA: &str = r#"{"emails":[{"email":"bea@example.com","principal":"bea"}]}"#;

/// The status that the server answers `GET /api/shares?scope=mine` with the
/// bearer `token`.
fn listing_status(rig: &Rig, token: &str) -> u16 {
    let bearer = format!("Bearer {token}");
    let answered = rig.runtime.block_on(rig.get(
        &Client::new(),
        "/api/shares?scope=mine",
        Some(("authorization", bearer.as_str())),
    ));
    answered.unwrap().status().as_u16()
}

#[test]
fn a_logout_after_the_admit_rule_drops_the_owner_revokes_the_token_and_it_stays_refused() {
    let mut rig = Rig::new(Made::Both);
    let server = rig.serve();
    rig.login().assert_ok();
    let item = rig.home.keychain_item().expect("the login saved a token");
    let (_, token) = item.split_once(' ').unwrap();
    let token = token.to_owned();
    assert_eq!(listing_status(&rig, &token), 200);
    drop(server.stop());

    rig.admit(ONLY_BEA, "");
    let server = rig.serve();
    assert_eq!(listing_status(&rig, &token), 401);
    let ran = rig.sharing(&["logout", "--yes", "--json"]);
    ran.assert_ok();
    let printed: Value = serde_json::from_str(ran.stdout.trim()).unwrap();
    assert_eq!(printed["data"]["revoked"], Value::Bool(true), "{printed}");
    assert_eq!(rig.home.keychain_item(), None);
    drop(server.stop());

    rig.admit(ALLOW_LIST, "");
    let _server = rig.serve();
    assert_eq!(listing_status(&rig, &token), 401);
}
