//! `flare serve` against DynamoDB Local and SeaweedFS stand-ins when
//! `hosted.teams` changes: the table records the teams of its first start,
//! a start under the other teams is refused while a team grant remains, so
//! no grant opens to another group of people, and once that grant is
//! revoked the start goes on.
//!
//! A hosted site connects its sign-in before it checks its stores and its
//! teams, so these tests use the rig's fake provider, and a start that gets
//! past the teams answers `/up`. The fake provider needs the generated CA,
//! which the children trust on Linux only, so these tests run on Linux.
use crate::hosted::{Made, Rig};
use crate::run::{Ran, write};
use crate::stand_in::dynamodb_client;
use aws_sdk_dynamodb::types::AttributeValue;

const SHARE: &str = "0123456789abcdef0123456789abcdef";

/// The rig of one test and its teams document.
struct Site {
    rig: Rig,
    document: std::path::PathBuf,
}

impl Site {
    fn new() -> Self {
        let rig = Rig::new(Made::Both);
        let document = rig.home.path().join("teams.json");
        write(
            &document,
            r#"{"teams": {"design": {"id": "g-design", "members": ["ana@example.com"]}}}"#,
        );
        Self { rig, document }
    }

    /// Writes `teams` as `hosted.teams`.
    fn teams(&self, teams: &str) {
        self.rig.configure(&format!(r#","teams":{teams}"#));
    }

    /// Starts `flare serve` with `teams` as `hosted.teams`, waits until it
    /// answers `/up`, which it does only after the stores and the teams
    /// pass, and stops it.
    fn past_the_teams(&self, teams: &str) {
        self.teams(teams);
        let stopped = self.rig.serve().stop();
        assert_eq!(
            stopped.code,
            Some(0),
            "flare serve did not exit 0 after SIGTERM"
        );
    }

    /// Runs `flare serve` to its end with `teams` as `hosted.teams`.
    fn refused(&self, teams: &str) -> Ran {
        self.teams(teams);
        self.rig.serve_to_end()
    }

    fn file(&self) -> String {
        format!(r#"{{"file":"{}"}}"#, self.document.display())
    }

    /// Writes a grant to the team `design` on the share [`SHARE`], as a
    /// `flare share --with team:design` would.
    fn grant_to_design(&self) {
        self.rig.runtime.block_on(async {
            dynamodb_client()
                .put_item()
                .table_name(&self.rig.table)
                .item("pk", AttributeValue::S(format!("SHARE#{SHARE}")))
                .item("sk", AttributeValue::S("G#team:design".to_owned()))
                .item("role", AttributeValue::S("reader".to_owned()))
                .send()
                .await
                .unwrap();
        });
    }

    /// Deletes that grant, as `flare revoke --with team:design` would.
    fn revoke_design(&self) {
        self.rig.runtime.block_on(async {
            dynamodb_client()
                .delete_item()
                .table_name(&self.rig.table)
                .key("pk", AttributeValue::S(format!("SHARE#{SHARE}")))
                .key("sk", AttributeValue::S("G#team:design".to_owned()))
                .send()
                .await
                .unwrap();
        });
    }
}

/// Asserts that the start was refused for the teams, naming the grant and
/// the command that revokes it.
fn refused_for_the_teams(ran: &Ran) {
    ran.assert_failed("flare::config::teams_changed");
    let all = ran.all();
    assert!(all.contains("team:design"), "{all}");
    assert!(all.contains(SHARE), "{all}");
    assert!(all.contains("flare revoke"), "{all}");
}

#[test]
fn a_directory_start_on_a_table_whose_stored_teams_hold_a_grant_is_refused_until_it_is_revoked() {
    let site = Site::new();
    site.past_the_teams(r#""stored""#);
    site.grant_to_design();
    refused_for_the_teams(&site.refused(&site.file()));
    site.past_the_teams(r#""stored""#);
    site.revoke_design();
    site.past_the_teams(&site.file());
}

#[test]
fn a_stored_start_on_a_table_whose_directory_teams_hold_a_grant_is_refused_until_it_is_revoked() {
    let site = Site::new();
    site.past_the_teams(&site.file());
    site.grant_to_design();
    refused_for_the_teams(&site.refused(r#""stored""#));
    site.past_the_teams(&site.file());
    site.revoke_design();
    site.past_the_teams(r#""stored""#);
}
