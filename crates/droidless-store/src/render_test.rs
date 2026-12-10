use super::*;
use crate::plan::{NotChecked, RemoteOnly};

const PACKAGE: &str = "com.example.app";

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_string(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

fn change(action: Action, part: Part, subject: &str, fields: Vec<FieldChange>) -> StoreChange {
    StoreChange {
        action,
        part,
        subject: subject.to_string(),
        fields,
    }
}

fn details_plan() -> StorePlan {
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::Details,
        "app.yml",
        vec![field(
            "contactEmail",
            Some("a@x.example"),
            Some("b@x.example"),
        )],
    ));
    plan
}

fn last_line(text: &str) -> &str {
    text.lines().last().unwrap_or("")
}

#[test]
fn render_says_nothing_to_send_when_the_plan_is_empty() {
    // Arrange
    let plan = StorePlan::new(PACKAGE);
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert_eq!(text, "Nothing to send.");
}

#[test]
fn render_shows_each_change_with_its_symbol_when_the_plan_has_three() {
    // Arrange
    let mut plan = details_plan();
    plan.changes.insert(
        0,
        change(
            Action::Create,
            Part::Text,
            "listings/fr-FR",
            vec![field("title", None, Some("Mon app"))],
        ),
    );
    plan.changes.push(change(
        Action::Delete,
        Part::Media,
        "listings/de-DE/icon",
        vec![],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "+ text listings/fr-FR",
        "    title: (none) -> \"Mon app\"",
        "~ details app.yml",
        "    contactEmail: \"a@x.example\" -> \"b@x.example\"",
        "- media listings/de-DE/icon",
        "The commit sends these changes to review.",
    ]
    .join("\n");
    assert_eq!(text, expected);
}

#[test]
fn render_shows_a_line_diff_when_a_description_has_several_lines() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::Text,
        "listings/en-US",
        vec![field("fullDescription", Some("a\nb\nc"), Some("a\nB\nc"))],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "    fullDescription:",
        "        …",
        "      - b",
        "      + B",
        "        …",
    ]
    .join("\n");
    assert!(text.contains(&expected), "{text}");
    assert!(text.starts_with("Changes to com.example.app:\n~ text listings/en-US\n"));
}

#[test]
fn render_diffs_lines_when_a_value_is_longer_than_eighty_characters() {
    // Arrange
    let long = "x".repeat(81);
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::Text,
        "listings/en-US",
        vec![field("shortDescription", Some("short"), Some(&long))],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert!(text.contains(&format!(
        "    shortDescription:\n      - short\n      + {long}\n"
    )));
}

#[test]
fn render_omits_the_header_when_only_remote_only_lines_remain() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.remote_only.push(RemoteOnly {
        part: Part::Text,
        subject: "listings/ja-JP".to_string(),
    });
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert_eq!(
        text,
        "On Play only (kept; --prune deletes them):\n  text listings/ja-JP"
    );
}

#[test]
fn render_shortens_hashes_and_names_files_when_media_changed() {
    // Arrange
    let hash = format!("sha256:1a2b3c4d5e6f{}", "0".repeat(52));
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::Media,
        "listings/en-US/screenshots/phoneScreenshots",
        vec![field(
            "2",
            Some(&hash),
            Some("play/listings/en-US/screenshots/phoneScreenshots/02-home.png"),
        )],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert!(
        text.contains("\n    2: sha256 1a2b3c4d5e6f -> 02-home.png\n"),
        "{text}"
    );
}

#[test]
fn render_marks_the_data_safety_comparison_when_the_form_changed() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::DataSafety,
        "data-safety.csv",
        vec![field(
            "sha256",
            Some("sha256:aaaaaaaaaaaaaaaa"),
            Some("sha256:bbbbbbbbbbbbbbbb"),
        )],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "~ data-safety data-safety.csv (compared with play/data-safety.lock; the API cannot read the form)",
        "    sha256: sha256 aaaaaaaaaaaa -> sha256 bbbbbbbbbbbb",
    ]
    .join("\n");
    assert_eq!(text, expected);
}

#[test]
fn render_names_review_when_the_commit_sends_changes() {
    // Arrange
    let plan = details_plan();
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert_eq!(
        last_line(&text),
        "The commit sends these changes to review."
    );
}

#[test]
fn render_says_nothing_was_sent_when_dry_run() {
    // Arrange
    let plan = details_plan();
    // Act
    let text = render(
        &plan,
        RenderOptions {
            dry_run: true,
            hold_review: true,
        },
    );
    // Assert
    assert_eq!(last_line(&text), "Dry run: nothing was sent.");
}

#[test]
fn render_says_review_is_held_when_hold_review() {
    // Arrange
    let plan = details_plan();
    // Act
    let text = render(
        &plan,
        RenderOptions {
            dry_run: false,
            hold_review: true,
        },
    );
    // Assert
    assert_eq!(
        last_line(&text),
        "The commit keeps these changes out of review until you send them in Play Console."
    );
}

#[test]
fn render_ends_without_a_review_line_when_only_data_safety_changed() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::DataSafety,
        "data-safety.csv",
        vec![field("sha256", None, Some("sha256:bbbbbbbbbbbbbbbb"))],
    ));
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    assert!(text.starts_with("Changes to com.example.app:"));
    assert!(!text.contains("review"), "{text}");
}

#[test]
fn render_lists_remote_only_and_not_checked_parts_when_there_are_some() {
    // Arrange
    let mut plan = details_plan();
    plan.remote_only.push(RemoteOnly {
        part: Part::Media,
        subject: "listings/ja-JP/icon".to_string(),
    });
    plan.not_checked.push(NotChecked {
        part: "data-safety".to_string(),
        reason: "the API cannot read the form".to_string(),
        console: "Play Console > App content".to_string(),
    });
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "~ details app.yml",
        "    contactEmail: \"a@x.example\" -> \"b@x.example\"",
        "On Play only (kept; --prune deletes them):",
        "  media listings/ja-JP/icon",
        "Not checked:",
        "  data-safety: the API cannot read the form (Play Console > App content)",
        "The commit sends these changes to review.",
    ]
    .join("\n");
    assert_eq!(text, expected);
}

#[test]
fn line_diff_collapses_equal_lines_when_one_line_changed() {
    // Arrange
    let (from, to) = ("a\nb\nc", "a\nB\nc");
    // Act
    let lines = line_diff(from, to);
    // Assert
    assert_eq!(lines, ["  …", "- b", "+ B", "  …"]);
}

#[test]
fn line_diff_adds_every_line_when_the_old_text_is_empty() {
    // Arrange
    let (from, to) = ("", "x\ny");
    // Act
    let lines = line_diff(from, to);
    // Assert
    assert_eq!(lines, ["+ x", "+ y"]);
}

#[test]
fn store_plan_json_has_kebab_parts_and_no_steps_when_serialised() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::DataSafety,
        "data-safety.csv",
        vec![field("sha256", None, Some("sha256:bbbb"))],
    ));
    // Act
    let json = serde_json::to_value(&plan).unwrap();
    // Assert
    assert_eq!(json["changes"][0]["part"], "data-safety");
    assert_eq!(json["changes"][0]["action"], "update");
    assert_eq!(json["packageName"], PACKAGE);
    let object = json.as_object().unwrap();
    assert!(object.contains_key("remoteOnly"));
    assert!(object.contains_key("notChecked"));
    assert!(!object.contains_key("steps"));
}

#[test]
fn render_shows_a_price_change_when_a_regional_price_differs() {
    // Arrange
    let (_dir, local) = crate::fixture_test::catalog_tree(&[
        ("data-safety.csv", "Question ID,Response\n"),
        (
            "subscriptions/pro.yml",
            &crate::fixture_test::pro_file("ACTIVE", "5.99 USD"),
        ),
    ]);
    let mut remote = crate::remote::Remote::default();
    remote
        .catalog
        .subscriptions
        .insert("pro".to_string(), crate::fixture_test::held_pro());
    remote.catalog.offers.insert(
        ("pro".to_string(), "monthly".to_string()),
        vec![crate::fixture_test::held_offer("trial")],
    );
    let options = crate::build::PlanOptions {
        parts: droidless_manifest::Parts::all(),
        prune: false,
    };
    let plan = crate::build::plan(PACKAGE, &local, &remote, &options, None).unwrap();
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "+ data-safety data-safety.csv (compared with play/data-safety.lock; the API cannot read the form)",
        "    sha256: (none) -> sha256 ",
        "~ subscriptions subscriptions/pro",
        "    basePlans[monthly].regionalConfigs[US].price: \"4.99 USD\" -> \"5.99 USD\"",
    ];
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), expected.len(), "{text}");
    for (line, wanted) in lines.iter().zip(expected) {
        assert!(line.starts_with(wanted), "{text}");
    }
}

#[test]
fn render_shows_the_notes_when_the_plan_has_one() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(change(
        Action::Update,
        Part::Products,
        "products/coins",
        vec![field("listings[en-US].title", Some("Old"), Some("Coins"))],
    ));
    plan.notes.push("a note".to_string());
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "~ products products/coins",
        "    listings[en-US].title: \"Old\" -> \"Coins\"",
        "Note: a note",
    ]
    .join("\n");
    assert_eq!(text, expected);
}
