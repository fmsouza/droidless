use std::collections::BTreeMap;

use droidless_manifest::{Part, Parts, WebPart};
use droidless_play::types::{AppDetails, Listing};
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, tree};

fn options(only: &[&str], prune: bool) -> PlanOptions {
    let names: Vec<String> = only.iter().map(|name| (*name).to_string()).collect();
    PlanOptions {
        parts: Parts::only(&names).unwrap(),
        prune,
    }
}

fn listing(language: &str, title: &str) -> Listing {
    Listing {
        language: Some(language.to_string()),
        title: Some(title.to_string()),
        ..Listing::default()
    }
}

fn remote(default_language: &str, listings: Vec<Listing>) -> Remote {
    Remote {
        details: AppDetails {
            default_language: Some(default_language.to_string()),
            ..AppDetails::default()
        },
        listings: listings
            .into_iter()
            .map(|listing| (listing.language.clone().unwrap(), listing))
            .collect::<BTreeMap<_, _>>(),
        images: BTreeMap::new(),
    }
}

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_string(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

#[test]
fn plan_is_empty_when_texts_and_details_match_after_normalisation() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/en-US/title.txt", b"Title\r\n"),
        ("app.yml", b"defaultLanguage: en-US\n"),
    ]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&[], false)).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert!(plan.steps.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_puts_only_the_changed_field_keeping_what_it_read_when_a_description_differs() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/en-US/title.txt", b"Title\n"),
        ("listings/en-US/full_description.txt", b"New text\n"),
    ]);
    let mut on_play = listing("en-US", "Title");
    on_play.full_description = Some("Old text".to_string());
    on_play.video = Some("https://youtu.be/x".to_string());
    on_play
        .unknown_fields
        .insert("newThing".to_string(), json!(1));
    let remote = remote("en-US", vec![on_play]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false)).unwrap();
    // Assert
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Update,
            part: Part::Text,
            subject: "listings/en-US".to_string(),
            fields: vec![field("fullDescription", Some("Old text"), Some("New text"))],
        }]
    );
    let [Step::PutListing { locale, body }] = plan.steps.as_slice() else {
        panic!("expected one PutListing, got {:?}", plan.steps);
    };
    assert_eq!(locale, "en-US");
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({
            "language": "en-US",
            "title": "Title",
            "fullDescription": "New text",
            "video": "https://youtu.be/x",
            "newThing": 1,
        })
    );
}

#[test]
fn plan_creates_a_listing_when_the_locale_is_new_on_play() {
    // Arrange
    let (_dir, local) = tree(&[("listings/de-DE/title.txt", b"Heading\n")]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false)).unwrap();
    // Assert
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, Action::Create);
    assert_eq!(plan.changes[0].subject, "listings/de-DE");
    assert_eq!(
        plan.changes[0].fields,
        [field("title", None, Some("Heading"))]
    );
    let [Step::PutListing { body, .. }] = plan.steps.as_slice() else {
        panic!("expected one PutListing, got {:?}", plan.steps);
    };
    assert_eq!(body.language.as_deref(), Some("de-DE"));
    assert_eq!(body.title.as_deref(), Some("Heading"));
}

#[test]
fn plan_leaves_a_field_alone_when_its_file_is_absent() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/short_description.txt", b"Short\n")]);
    let mut on_play = listing("en-US", "Title");
    on_play.short_description = Some("Short".to_string());
    let remote = remote("en-US", vec![on_play]);
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false)).unwrap();
    // Assert
    assert!(plan.is_empty());
    assert_eq!(plan.package_name, PACKAGE);
}

#[test]
fn plan_reports_a_remote_only_locale_and_deletes_nothing_when_prune_is_off() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"New\n")]);
    let remote = remote(
        "en-US",
        vec![listing("en-US", "Old"), listing("fr-FR", "Titre")],
    );
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], false)).unwrap();
    // Assert
    assert_eq!(
        plan.remote_only,
        [RemoteOnly {
            part: Part::Text,
            subject: "listings/fr-FR".to_string()
        }]
    );
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, Action::Update);
    assert_eq!(plan.deletions(), 0);
}

#[test]
fn plan_deletes_a_remote_only_locale_when_prune_is_on() {
    // Arrange
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"Title\n")]);
    let remote = remote(
        "en-US",
        vec![listing("en-US", "Title"), listing("fr-FR", "Titre")],
    );
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["text"], true)).unwrap();
    // Assert
    assert!(plan.remote_only.is_empty());
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Delete,
            part: Part::Text,
            subject: "listings/fr-FR".to_string(),
            fields: Vec::new(),
        }]
    );
    assert!(matches!(
        plan.steps.as_slice(),
        [Step::DeleteListing { locale }] if locale == "fr-FR"
    ));
}

#[test]
fn plan_is_a_listing_error_when_prune_would_delete_the_default_language() {
    // Arrange
    let (_dir, local) = tree(&[("listings/de-DE/title.txt", b"Heading\n")]);
    let remote = remote("en-US", vec![listing("en-US", "Title")]);
    // Act
    let error = plan(PACKAGE, &local, &remote, &options(&["text"], true)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[listing] --prune would delete the listing of en-US, the app's default language — change defaultLanguage in play/app.yml to another language (push sends it first unless --only leaves details out), or keep play/listings/en-US"
    );
}

#[test]
fn plan_deletes_the_old_default_language_when_app_yml_moves_the_default_and_prune_is_on() {
    // Arrange
    let (_dir, local) = tree(&[
        ("listings/de-DE/title.txt", b"Heading\n"),
        ("app.yml", b"defaultLanguage: de-DE\n"),
    ]);
    let remote = remote(
        "en-US",
        vec![listing("de-DE", "Heading"), listing("en-US", "Title")],
    );
    // Act
    let moved = plan(
        PACKAGE,
        &local,
        &remote,
        &options(&["text", "details"], true),
    )
    .unwrap();
    let text_only = plan(PACKAGE, &local, &remote, &options(&["text"], true));
    // Assert
    let subjects: Vec<_> = moved
        .changes
        .iter()
        .map(|change| (change.action, change.subject.as_str()))
        .collect();
    assert_eq!(
        subjects,
        [
            (Action::Update, "app.yml"),
            (Action::Delete, "listings/en-US")
        ]
    );
    assert_eq!(text_only.unwrap_err().exit_code(), 20);
}

#[test]
fn plan_patches_only_the_changed_contact_detail_when_app_yml_differs() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"defaultLanguage: en-US\ncontact:\n  email: new@b.example\n  website: https://b.example\n",
    )]);
    let mut remote = remote("en-US", Vec::new());
    remote.details.contact_email = Some("old@b.example".to_string());
    remote.details.contact_website = Some("https://b.example".to_string());
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&["details"], false)).unwrap();
    // Assert
    assert_eq!(
        plan.changes,
        [StoreChange {
            action: Action::Update,
            part: Part::Details,
            subject: "app.yml".to_string(),
            fields: vec![field(
                "contactEmail",
                Some("old@b.example"),
                Some("new@b.example")
            )],
        }]
    );
    let [Step::PatchDetails { body }] = plan.steps.as_slice() else {
        panic!("expected one PatchDetails, got {:?}", plan.steps);
    };
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({"contactEmail": "new@b.example"})
    );
}

#[test]
fn plan_lists_web_parts_as_not_checked_when_app_yml_holds_them() {
    // Arrange
    let (_dir, local) = tree(&[("app.yml", b"category: TOOLS\nmanagedPublishing: true\n")]);
    let remote = remote("en-US", Vec::new());
    // Act
    let plan = plan(PACKAGE, &local, &remote, &options(&[], false)).unwrap();
    // Assert
    assert_eq!(
        plan.not_checked,
        [NotChecked {
            part: "settings".to_string(),
            reason: "needs a Play Console session, which droidless does not have yet".to_string(),
            console: WebPart::Settings.console().to_string(),
        }]
    );
    assert!(plan.is_empty());
}
