use super::*;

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

#[test]
fn deletions_counts_each_dropped_image_when_a_media_group_shrinks() {
    // Arrange
    let mut plan = StorePlan::new("com.example.app");
    plan.changes.push(change(
        Action::Update,
        Part::Media,
        "listings/en-US/screenshots/phoneScreenshots",
        vec![
            field("1", Some("sha256:aa"), Some("play/a.png")),
            field("3", Some("sha256:bb"), None),
            field("4", Some("sha256:cc"), None),
        ],
    ));
    plan.changes
        .push(change(Action::Delete, Part::Text, "listings/fr-FR", vec![]));
    // Act
    let deletions = plan.deletions();
    // Assert
    assert_eq!(deletions, 3);
    assert_eq!(plan.in_edit(), 2);
    assert!(!plan.is_empty());
}

#[test]
fn deletions_counts_each_position_when_a_whole_media_group_is_deleted() {
    // Arrange
    let mut plan = StorePlan::new("com.example.app");
    plan.changes.push(change(
        Action::Delete,
        Part::Media,
        "listings/en-US/screenshots/phoneScreenshots",
        vec![
            field("1", Some("sha256:aa"), None),
            field("2", Some("sha256:bb"), None),
            field("3", Some("sha256:cc"), None),
        ],
    ));
    plan.changes
        .push(change(Action::Delete, Part::Text, "listings/fr-FR", vec![]));
    // Act
    let deletions = plan.deletions();
    // Assert
    assert_eq!(deletions, 4);
    assert_eq!(plan.in_edit(), 2);
}

#[test]
fn in_edit_skips_data_safety_when_the_plan_also_changes_details() {
    // Arrange
    let mut plan = StorePlan::new("com.example.app");
    plan.changes.push(change(
        Action::Update,
        Part::DataSafety,
        "data-safety.csv",
        vec![],
    ));
    plan.changes
        .push(change(Action::Update, Part::Details, "app.yml", vec![]));
    plan.steps.push(Step::SendDataSafety);
    // Act
    let in_edit = plan.in_edit();
    // Assert
    assert_eq!(in_edit, 1);
    assert_eq!(plan.deletions(), 0);
    assert_eq!(plan.steps.len(), 1);
}

#[test]
fn is_empty_holds_when_the_plan_has_no_change() {
    // Arrange
    let plan = StorePlan::new("com.example.app");
    // Act
    let empty = plan.is_empty();
    // Assert
    assert!(empty);
    assert_eq!(plan.deletions(), 0);
}
