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
