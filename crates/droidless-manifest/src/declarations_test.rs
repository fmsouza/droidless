use crate::AppFile;

use super::*;

/// The design's `declarations:` example (M6 design, "app.yml: declarations").
const DESIGN_EXAMPLE: &str = "\
declarations:
  privacyPolicy: https://example.com/privacy
  ads: false
  appAccess:
    restricted: true
    logins:
      - name: Reviewer
        username: review@example.com
        passwordSecret: DROIDLESS_DEMO_PASSWORD   # a store entry or variable; never the value
        instructions: Sign in with these details.
  targetAudience:
    ages: [18+]            # 5-, 6-8, 9-12, 13-15, 16-17, 18+
    appealsToChildren: false
  advertisingId: false
  governmentApp: false
  financialFeatures: []    # [] is \"none\"
  healthFeatures: []
  news: false
  contentRating:
    email: rating@example.com
    category: utility      # the IARC category
    answers: content-rating.yml
";

fn parse(text: &str) -> droidless_core::Result<AppFile> {
    AppFile::parse(text, "play/app.yml")
}

#[test]
fn parse_reads_every_declaration_when_the_design_example_is_given() {
    // Arrange
    let text = DESIGN_EXAMPLE;
    // Act
    let file = parse(text).unwrap();
    // Assert
    let expected = Declarations {
        privacy_policy: Some("https://example.com/privacy".into()),
        ads: Some(false),
        app_access: Some(AppAccess {
            restricted: true,
            logins: vec![Login {
                name: "Reviewer".into(),
                username: "review@example.com".into(),
                password_entry: Some("DROIDLESS_DEMO_PASSWORD".into()),
                instructions: "Sign in with these details.".into(),
            }],
        }),
        target_audience: Some(TargetAudience {
            ages: vec![AgeGroup::EighteenPlus],
            appeals_to_children: false,
        }),
        advertising_id: Some(false),
        government_app: Some(false),
        financial_features: Some(Vec::new()),
        health_features: Some(Vec::new()),
        news: Some(false),
        content_rating: Some(ContentRating {
            email: "rating@example.com".into(),
            category: "utility".into(),
            answers: "content-rating.yml".into(),
        }),
    };
    assert_eq!(file.declarations, Some(expected));
}

#[test]
fn parse_reads_every_age_group_when_each_is_named() {
    // Arrange
    let text = "declarations:\n  targetAudience:\n    ages: [5-, 6-8, 9-12, 13-15, 16-17, 18+]\n    appealsToChildren: true\n";
    // Act
    let file = parse(text).unwrap();
    // Assert
    let audience = file.declarations.unwrap().target_audience.unwrap();
    assert_eq!(audience.ages, AgeGroup::ALL);
    assert!(audience.appeals_to_children);
}

#[test]
fn parse_refuses_when_a_declaration_key_is_unknown() {
    // Arrange
    let text =
        "declarations:\n  privacyPolicy: https://example.com/privacy\n  contentRatings: {}\n";
    // Act
    let error = parse(text).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error.to_string().starts_with("[config] play/app.yml:"),
        "{error}"
    );
    assert!(error.to_string().contains("contentRatings"), "{error}");
}

#[test]
fn parse_refuses_when_a_login_names_its_password_itself() {
    // Arrange
    let text = "declarations:\n  appAccess:\n    restricted: true\n    logins:\n      - name: Reviewer\n        username: review@example.com\n        password: hunter2\n        instructions: Sign in.\n";
    // Act
    let error = parse(text).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(!error.to_string().contains("hunter2"), "{error}");
}

#[test]
fn parse_refuses_when_an_age_group_is_unknown() {
    // Arrange
    let text = "declarations:\n  targetAudience:\n    ages: [7-9]\n    appealsToChildren: false\n";
    // Act
    let error = parse(text).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
}

#[test]
fn to_yaml_reads_back_what_it_writes_when_every_declaration_is_set() {
    // Arrange
    let original = parse(DESIGN_EXAMPLE).unwrap();
    // Act
    let yaml = original.to_yaml().unwrap();
    let back = parse(&yaml).unwrap();
    // Assert
    assert_eq!(back, original);
    assert!(
        yaml.contains("passwordSecret: DROIDLESS_DEMO_PASSWORD"),
        "{yaml}"
    );
}

#[test]
fn password_entry_name_is_the_demo_entry_when_the_login_names_none() {
    // Arrange
    let mut login = Login {
        name: "Reviewer".into(),
        username: "review@example.com".into(),
        password_entry: None,
        instructions: "Sign in.".into(),
    };
    // Act
    let default = login.password_entry_name().to_owned();
    login.password_entry = Some("REVIEWER_PASSWORD".into());
    let named = login.password_entry_name();
    // Assert
    assert_eq!(default, DEMO_PASSWORD_ENTRY);
    assert_eq!(named, "REVIEWER_PASSWORD");
}

#[test]
fn validate_refuses_when_a_financial_feature_is_unknown_naming_the_allowed_ones() {
    // Arrange
    let declarations = Declarations {
        financial_features: Some(vec!["other".into(), "lottery".into()]),
        ..Declarations::default()
    };
    // Act
    let problems = declarations.validate();
    // Assert
    assert_eq!(problems.len(), 1, "{problems:?}");
    let problem = &problems[0];
    assert!(
        problem.starts_with("declarations.financialFeatures names lottery"),
        "{problem}"
    );
    assert!(problem.contains("[] for none"), "{problem}");
    for name in FINANCIAL_FEATURES {
        assert!(problem.contains(name), "{problem} lacks {name}");
    }
}

#[test]
fn validate_refuses_when_a_feature_list_names_none() {
    // Arrange
    let declarations = Declarations {
        health_features: Some(vec!["none".into()]),
        ..Declarations::default()
    };
    // Act
    let problems = declarations.validate();
    // Assert
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("declarations.healthFeatures names none"),
        "{}",
        problems[0]
    );
}

#[test]
fn validate_finds_nothing_when_the_lists_are_empty_or_name_known_choices() {
    // Arrange
    let declarations = Declarations {
        financial_features: Some(vec![FINANCIAL_FEATURES[0].into()]),
        health_features: Some(Vec::new()),
        ..Declarations::default()
    };
    // Act
    let problems = declarations.validate();
    // Assert
    assert!(problems.is_empty(), "{problems:?}");
}
