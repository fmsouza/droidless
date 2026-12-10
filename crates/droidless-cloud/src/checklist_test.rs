use super::*;
use crate::Wanted;
use crate::fixture::{EMAIL, PROJECT, bootstrap};

#[test]
fn by_hand_links_every_step_to_the_console_when_there_is_no_cloud_login() {
    // Arrange
    let request = bootstrap(Wanted::Key);
    // Act
    let plan = by_hand(&request).unwrap();
    // Assert
    let (last, others) = plan.steps.split_last().unwrap();
    assert_eq!(plan.steps.len(), 5);
    for step in others {
        assert_eq!(step.action, "manual");
        assert_eq!(step.area, "cloud");
        assert!(!step.checked);
        assert!(step.web);
        assert!(
            step.details
                .starts_with("https://console.cloud.google.com/"),
            "{}",
            step.details
        );
    }
    assert!(
        others[0]
            .details
            .starts_with("https://console.cloud.google.com/projectcreate")
    );
    assert!(others[1].details.contains(&format!(
        "https://console.cloud.google.com/apis/library/sts.googleapis.com?project={PROJECT}"
    )));
    assert!(others[2].details.starts_with(&format!(
        "https://console.cloud.google.com/iam-admin/serviceaccounts/create?project={PROJECT}"
    )));
    assert!(others[3].details.contains(&format!(
        "https://console.cloud.google.com/iam-admin/serviceaccounts?project={PROJECT}"
    )));
    assert!(others[3].details.contains("Keys"));
    assert_eq!(last, &invitation("5555555555", EMAIL));
}

#[test]
fn by_hand_leaves_out_the_key_when_none_is_wanted() {
    // Arrange
    let request = bootstrap(Wanted::Nothing);
    // Act
    let plan = by_hand(&request).unwrap();
    // Assert
    let subjects: Vec<&str> = plan
        .steps
        .iter()
        .map(|step| step.subject.as_str())
        .collect();
    assert!(!subjects.contains(&"key"));
    assert_eq!(plan.steps.len(), 4);
}

#[test]
fn invitation_is_an_unchecked_web_step_when_made_for_a_developer() {
    // Arrange
    let developer = "5555555555";
    // Act
    let step = invitation(developer, EMAIL);
    // Assert
    assert_eq!(step.area, "cloud");
    assert_eq!(step.action, "manual");
    assert_eq!(step.subject, format!("invite {EMAIL} to Play"));
    assert!(step.web);
    assert!(!step.checked);
    assert_eq!(
        step.details,
        format!(
            "Open https://play.google.com/console/u/0/developers/{developer}/users-and-permissions, choose \"Invite new users\", enter {EMAIL}, and give it the permissions your commands need (docs/cloud.md lists them); or, with a Play Console session (droidless auth login), run droidless users invite --service-account --app <package>. \"droidless api POST /androidpublisher/v3/applications/<package>/edits\" answers 200 once it works."
        )
    );
}

#[test]
fn by_hand_refuses_an_id_that_would_change_a_link_when_it_holds_a_query() {
    // Arrange
    let mut project = bootstrap(Wanted::Key);
    project.project = String::from("x&y");
    let mut account = bootstrap(Wanted::Key);
    account.account_id = String::from("abc");
    // Act
    let refused_project = by_hand(&project);
    let refused_account = by_hand(&account);
    // Assert
    assert_eq!(
        refused_project.unwrap_err().stage(),
        droidless_core::Stage::Usage
    );
    assert_eq!(
        refused_account.unwrap_err().stage(),
        droidless_core::Stage::Usage
    );
}
