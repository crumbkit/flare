//! Unit tests of the version item of an HTML share, and of the shapes a
//! grant item may hold.

use super::{
    Item, attr, grant_from, grantee_entry_from, grantee_entry_item, number, text, version_from,
    version_item,
};
use crate::dynamodb::keys::share_partition;
use flare_core::{
    Audience, DocumentText, FileId, Grant, Grantee, Group, HtmlFile, PersonId, Reader, Role,
    ShareContent, ShareId, ShareVersion, SharedVersion, TeamName, Timestamp,
};

fn version(content: ShareContent) -> SharedVersion {
    SharedVersion::new(
        ShareId::from_random([1; 16]),
        ShareVersion::first(),
        content,
        PersonId::try_from("owner@example.com").unwrap(),
        Timestamp::from_secs(20),
    )
}

fn html(size: usize) -> ShareContent {
    ShareContent::Html(HtmlFile::new(FileId::from_random([5; 16]), size).unwrap())
}

#[test]
fn an_html_version_item_holds_the_file_id_and_size_and_no_text() {
    let item = version_item(&version(html(1_234))).unwrap();
    assert_eq!(item.get(attr::KIND), Some(&text("html")));
    assert_eq!(item.get(attr::HTML_FILE), Some(&text(&"05".repeat(16))));
    assert!(item.contains_key(attr::HTML_SIZE));
    assert!(!item.contains_key(attr::TEXT));
}

#[test]
fn an_html_version_reads_back_from_its_item() {
    let written = version(html(4 * 1024 * 1024));
    let item = version_item(&written).unwrap();
    let read = version_from(&item, written.share(), written.number()).unwrap();
    assert_eq!(read, written);
}

#[test]
fn a_markdown_version_still_reads_back_from_its_item() {
    let written = version(ShareContent::Document(
        DocumentText::try_from("# Notes\n").unwrap(),
    ));
    let item = version_item(&written).unwrap();
    assert_eq!(item.get(attr::KIND), Some(&text("document")));
    let read = version_from(&item, written.share(), written.number()).unwrap();
    assert_eq!(read, written);
}

#[test]
fn an_html_item_without_a_file_id_is_malformed() {
    let written = version(html(10));
    let mut item: Item = version_item(&written).unwrap();
    item.remove(attr::HTML_FILE);
    assert!(version_from(&item, written.share(), written.number()).is_err());
}

/// A grant item as the services write it: `grantee` with `role`, and the
/// optional audience and directory team id.
fn grant_item(grantee: &str, role: &str, audience: Option<&str>, team_id: Option<&str>) -> Item {
    let share = ShareId::from_random([1; 16]);
    let mut item = Item::from([
        (attr::PK.to_owned(), text(&share_partition(&share))),
        (attr::SK.to_owned(), text(&format!("G#{grantee}"))),
        (attr::ROLE.to_owned(), text(role)),
        (attr::GRANTED_BY.to_owned(), text("owner@example.com")),
        (attr::CREATED.to_owned(), number(20)),
        (
            attr::REV.to_owned(),
            text("00112233445566778899aabbccddeeff"),
        ),
    ]);
    if let Some(audience) = audience {
        item.insert(attr::AUDIENCE.to_owned(), text(audience));
    }
    if let Some(team_id) = team_id {
        item.insert(attr::TEAM_ID.to_owned(), text(team_id));
    }
    item
}

/// The grant a grant item holds, or `None` when the item is malformed.
fn read(item: &Item) -> Option<Grant> {
    grant_from(item, &ShareId::from_random([1; 16]))
        .ok()
        .map(|held| held.grant)
}

/// A grant's grantee as text, its role, its audience and its team id.
fn shape(grant: &Grant) -> (String, Role, Option<String>, Option<String>) {
    (
        grant.grantee().principal_id().as_str().to_owned(),
        grant.role(),
        grant
            .audience()
            .map(|audience| audience.as_str().to_owned()),
        grant.team_id().map(|id| id.as_str().to_owned()),
    )
}

#[test]
fn every_grant_shape_the_services_write_still_parses() {
    let cases = [
        ("reader@example.com", "reader", None, None, Role::Reader),
        ("admin@example.com", "admin", None, None, Role::Admin),
        ("team:design", "reader", None, None, Role::Reader),
        ("team:design", "reader", None, Some("02abc9x"), Role::Reader),
        (
            "everyone",
            "reader",
            Some("example.com"),
            None,
            Role::Reader,
        ),
        ("everyone", "reader", Some("admitted"), None, Role::Reader),
        ("everyone", "reader", Some("signed-in"), None, Role::Reader),
    ];
    for (grantee, role, audience, team_id, expected) in cases {
        let item = grant_item(grantee, role, audience, team_id);
        let grant =
            read(&item).unwrap_or_else(|| panic!("{grantee} {role} {audience:?} {team_id:?}"));
        assert_eq!(
            shape(&grant),
            (
                grantee.to_owned(),
                expected,
                audience.map(str::to_owned),
                team_id.map(str::to_owned)
            ),
        );
    }
}

#[test]
fn a_grant_item_for_a_person_with_an_audience_is_malformed() {
    for item in [
        grant_item("reader@example.com", "reader", Some("example.com"), None),
        grant_item("reader@example.com", "reader", None, Some("02abc9x")),
    ] {
        assert!(read(&item).is_none(), "{item:?}");
    }
}

#[test]
fn a_team_or_everyone_grant_with_admin_is_malformed() {
    for item in [
        grant_item("team:design", "admin", None, None),
        grant_item("team:design", "admin", None, Some("02abc9x")),
        grant_item("everyone", "admin", Some("example.com"), None),
    ] {
        assert!(read(&item).is_none(), "{item:?}");
    }
}

#[test]
fn an_everyone_grant_without_an_audience_is_malformed() {
    for item in [
        grant_item("everyone", "reader", None, None),
        grant_item("everyone", "reader", Some("signed-in"), Some("02abc9x")),
    ] {
        assert!(read(&item).is_none(), "{item:?}");
    }
}

#[test]
fn a_team_grant_with_an_audience_is_malformed() {
    for item in [
        grant_item("team:design", "reader", Some("example.com"), None),
        grant_item("team:design", "reader", Some("signed-in"), Some("02abc9x")),
    ] {
        assert!(read(&item).is_none(), "{item:?}");
    }
}

#[test]
fn a_grant_to_a_team_id_whose_name_is_not_a_team_name_is_malformed() {
    for grantee in ["team:Not_A_Name", "team:", "team:design!"] {
        for item in [
            grant_item(grantee, "reader", None, None),
            grant_item(grantee, "reader", None, Some("02abc9x")),
            grant_item(grantee, "admin", None, None),
        ] {
            assert!(read(&item).is_none(), "{item:?}");
        }
    }
}

/// A grant on a share to `grantee`, and the reader whose list holds it.
fn listed(grantee: Grantee) -> (Grant, Reader) {
    let reader = grantee.reader();
    let grant = Grant::new(
        ShareId::from_random([1; 16]),
        grantee,
        PersonId::try_from("owner@example.com").unwrap(),
        Timestamp::from_secs(20),
    );
    (grant, reader)
}

fn person(role: Role) -> Grantee {
    Grantee::Person {
        id: PersonId::try_from("reader@example.com").unwrap(),
        role,
    }
}

#[test]
fn a_grantee_list_entry_reads_back_as_the_grant_it_lists() {
    for grantee in [
        person(Role::Reader),
        person(Role::Admin),
        Grantee::Team {
            name: TeamName::try_from("design").unwrap(),
            id: None,
        },
        Grantee::Everyone {
            audience: Audience::try_from("example.com").unwrap(),
        },
    ] {
        let (grant, reader) = listed(grantee);
        let item = grantee_entry_item(&grant);
        assert!(grantee_entry_from(&item, &reader) == Ok(grant), "{item:?}");
    }
}

#[test]
fn a_persons_list_entry_with_an_audience_or_a_team_id_is_malformed() {
    let (grant, reader) = listed(person(Role::Reader));
    assert!(matches!(reader, Reader::Person(_)));
    for (name, value) in [(attr::AUDIENCE, "example.com"), (attr::TEAM_ID, "02abc9x")] {
        let mut item = grantee_entry_item(&grant);
        item.insert(name.to_owned(), text(value));
        assert!(grantee_entry_from(&item, &reader).is_err(), "{item:?}");
    }
}

#[test]
fn a_group_list_entry_of_a_shape_flare_never_writes_is_malformed() {
    let team = Grantee::Team {
        name: TeamName::try_from("design").unwrap(),
        id: None,
    };
    let (grant, reader) = listed(team);
    let mut item = grantee_entry_item(&grant);
    item.insert(attr::AUDIENCE.to_owned(), text("example.com"));
    assert!(grantee_entry_from(&item, &reader).is_err(), "{item:?}");
    let everyone = Grantee::Everyone {
        audience: Audience::try_from("example.com").unwrap(),
    };
    let (grant, reader) = listed(everyone);
    assert_eq!(reader, Reader::Group(Group::Everyone));
    let mut item = grantee_entry_item(&grant);
    item.remove(attr::AUDIENCE);
    assert!(grantee_entry_from(&item, &reader).is_err(), "{item:?}");
}
