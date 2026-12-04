use super::*;

const DEV: &str = "1111111111111111111";

#[test]
fn checklists_start_at_the_app_list_and_open_app_content_when_a_developer_is_given() {
    // Arrange
    let steps = [
        privacy_policy_checklist(Some(DEV)),
        ads_checklist(Some(DEV)),
        advertising_id_checklist(Some(DEV)),
        government_apps_checklist(Some(DEV)),
        financial_features_checklist(Some(DEV)),
        health_checklist(Some(DEV)),
        news_checklist(Some(DEV)),
        app_access_checklist(Some(DEV)),
        target_audience_checklist(Some(DEV)),
        content_rating_checklist(Some(DEV)),
        data_safety_checklist(Some(DEV)),
    ];
    // Act
    let consoles: Vec<&str> = steps.iter().map(|step| step.console.as_str()).collect();
    // Assert
    for step in &steps {
        assert_eq!(step.steps[0], APP_CONTENT, "{}", step.title);
        assert_eq!(step.steps.len(), 2, "{}", step.title);
    }
    assert!(
        consoles
            .iter()
            .all(|console| console.ends_with(&format!("/developers/{DEV}/app-list"))),
        "{consoles:?}"
    );
}

#[test]
fn financial_features_checklist_offers_none_when_no_developer_is_given() {
    // Arrange
    let developer = None;
    // Act
    let step = financial_features_checklist(developer);
    // Assert
    assert_eq!(step.title, "Declare the financial features");
    assert!(step.steps[1].contains("None"), "{}", step.steps[1]);
}

#[test]
fn content_rating_checklist_names_the_answers_file_and_the_iarc_terms_when_asked() {
    // Arrange
    let developer = Some(DEV);
    // Act
    let step = content_rating_checklist(developer);
    // Assert
    assert_eq!(step.title, "Fill the content-rating questionnaire");
    assert!(
        step.steps[1].contains("play/content-rating.yml"),
        "{}",
        step.steps[1]
    );
    assert!(step.steps[1].contains("IARC terms"), "{}", step.steps[1]);
}

#[test]
fn app_access_checklist_asks_for_each_login_when_asked() {
    // Arrange
    let developer = None;
    // Act
    let step = app_access_checklist(developer);
    // Assert
    assert_eq!(step.title, "Give the reviewers access");
    assert!(step.steps[1].contains("login"), "{}", step.steps[1]);
}

#[test]
fn testing_checklists_open_the_track_and_name_it_when_a_track_is_given() {
    // Arrange
    let steps = [
        track_lists_checklist(Some(DEV), "beta"),
        track_countries_checklist(Some(DEV), "beta"),
        track_sync_checklist(Some(DEV), "beta"),
    ];
    // Act
    let firsts: Vec<&str> = steps.iter().map(|step| step.steps[0].as_str()).collect();
    // Assert
    for first in firsts {
        assert_eq!(
            first,
            "Open the app, then Test and release, Testing, and the track beta"
        );
    }
    for step in &steps {
        assert!(step.title.contains(" beta"), "{}", step.title);
        assert!(
            step.console
                .ends_with(&format!("/developers/{DEV}/app-list"))
        );
    }
}

#[test]
fn email_list_checklists_name_the_list_when_one_is_given() {
    // Arrange
    let developer = Some(DEV);
    // Act
    let create = email_list_checklist(developer, "QA team");
    let update = email_list_update_checklist(developer, "QA team");
    let see = email_lists_checklist(developer);
    // Assert
    assert_eq!(see.title, "See the email lists");
    assert_eq!(create.title, "Create the email list QA team");
    assert_eq!(
        update.title,
        "Change the addresses of the email list QA team"
    );
    assert!(update.steps.iter().any(|step| step.contains("QA team")));
}

#[test]
fn review_send_checklist_opens_the_publishing_overview_when_a_developer_is_given() {
    // Arrange
    let developer = Some(DEV);
    // Act
    let step = review_send_checklist(developer);
    // Assert
    assert_eq!(step.title, "Send the changes for review");
    assert_eq!(step.steps[0], "Open the app, then Publishing overview");
    assert!(
        step.steps[1].contains("Send changes for review"),
        "{step:?}"
    );
    assert!(
        step.console
            .ends_with(&format!("/developers/{DEV}/app-list"))
    );
    assert!(step.verify.is_some());
}

#[test]
fn review_status_checklist_reads_the_publishing_overview_when_a_developer_is_given() {
    // Arrange
    let developer = Some(DEV);
    // Act
    let step = review_status_checklist(developer);
    // Assert
    assert_eq!(step.steps[0], "Open the app, then Publishing overview");
    assert!(!step.title.contains("Send"), "{step:?}");
    assert!(
        step.console
            .ends_with(&format!("/developers/{DEV}/app-list"))
    );
}
