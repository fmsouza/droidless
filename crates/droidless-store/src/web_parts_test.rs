use std::collections::BTreeMap;

use droidless_core::{Error, Stage};
use droidless_manifest::{AgeGroup, AppAccess, Login, Part, PlayDir, TargetAudience, load};

use super::*;
use crate::declarations::ads_checklist;
use crate::fixture_test::{PACKAGE, play_over, tree};
use crate::plan::{Action, StoreChange};
use crate::pull::{Content, pull_plan};
use crate::remote::Remote;
use crate::{PlanOptions, PushOptions, RenderOptions, plan, push, render};

/// A session that holds `held`, writes every change but those whose subject is in `by_hand`, and
/// records what it was asked.
#[derive(Default)]
struct FakeWeb {
    held: BTreeMap<WebPart, WebState>,
    by_hand: Vec<&'static str>,
    reads: Vec<WebPart>,
    written: Vec<String>,
    /// The subject whose write meets a challenge.
    fails: Option<&'static str>,
    /// Whether that write saved its form before it failed.
    saved_then_failed: bool,
}

impl WebParts for FakeWeb {
    fn covers(&self, part: WebPart) -> bool {
        part == WebPart::Declarations
    }

    fn read(&mut self, _package: &str, part: WebPart) -> Result<WebState> {
        self.reads.push(part);
        self.held
            .get(&part)
            .cloned()
            .ok_or_else(|| Error::new(Stage::Run, "FakeWeb holds no such part"))
    }

    fn sort(&self, _held: &WebState, _want: &WebState, changes: Vec<WebChange>) -> Sorted {
        let mut sorted = Sorted::default();
        for change in changes {
            if self.by_hand.contains(&change.subject.as_str()) {
                sorted.by_hand.push(ByHand {
                    change,
                    step: ads_checklist(None),
                });
            } else {
                sorted.writes.push(change);
            }
        }
        sorted
    }

    fn write(
        &mut self,
        _package: &str,
        change: &WebChange,
        _want: &WebState,
    ) -> std::result::Result<(), WriteFailed> {
        if self.fails == Some(change.subject.as_str()) {
            return Err(WriteFailed {
                error: Error::new(
                    Stage::WebSession,
                    "Google asked to confirm the sign-in under --no-input",
                )
                .with_fix("run droidless auth login"),
                saved: self.saved_then_failed,
            });
        }
        self.written.push(change.subject.clone());
        Ok(())
    }
}

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_owned(),
        from: from.map(str::to_owned),
        to: to.map(str::to_owned),
    }
}

fn declarations_change(subject: &str, fields: Vec<FieldChange>) -> WebChange {
    WebChange {
        part: WebPart::Declarations,
        subject: subject.to_owned(),
        fields,
    }
}

fn options(only: &[&str]) -> PlanOptions {
    let names: Vec<String> = only.iter().map(|name| (*name).to_owned()).collect();
    PlanOptions {
        parts: Parts::only(&names).unwrap(),
        prune: false,
    }
}

fn holding(declarations: Declarations) -> FakeWeb {
    FakeWeb {
        held: BTreeMap::from([(WebPart::Declarations, WebState::declarations(declarations))]),
        ..FakeWeb::default()
    }
}

/// The plan of `local` against an empty Play and `web`'s Console.
fn plan_with(local: &PlayDir, only: &[&str], web: &mut FakeWeb) -> StorePlan {
    let options = options(only);
    let held = read_web(web, PACKAGE, &options.parts.web(local.app.as_ref())).unwrap();
    let read = WebRead {
        held: &held,
        parts: &*web,
    };
    plan(PACKAGE, local, &Remote::default(), &options, Some(&read)).unwrap()
}

const POLICY: &str = "https://example.com/privacy";

fn reviewer(name: &str, entry: Option<&str>) -> Login {
    Login {
        name: name.to_owned(),
        username: "review@example.com".to_owned(),
        password_entry: entry.map(str::to_owned),
        instructions: "Sign in with these details.".to_owned(),
    }
}

/// What the Console holds in the tests: a privacy policy, no ads, an 18+ audience and one
/// reviewer login.
fn held_declarations() -> Declarations {
    Declarations {
        privacy_policy: Some(POLICY.to_owned()),
        ads: Some(false),
        app_access: Some(AppAccess {
            restricted: true,
            logins: vec![reviewer("Reviewer", None)],
        }),
        target_audience: Some(TargetAudience {
            ages: vec![AgeGroup::EighteenPlus],
            appeals_to_children: false,
        }),
        government_app: Some(false),
        financial_features: Some(Vec::new()),
        ..Declarations::default()
    }
}

#[test]
fn plan_lists_only_changed_fields_when_declarations_differ() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"declarations:\n  privacyPolicy: https://example.com/new-privacy\n  ads: false\n  governmentApp: false\n  financialFeatures: []\n",
    )]);
    let mut web = holding(Declarations {
        privacy_policy: Some(POLICY.to_owned()),
        ads: None,
        government_app: Some(false),
        financial_features: Some(Vec::new()),
        advertising_id: Some(true),
        ..Declarations::default()
    });
    // Act
    let plan = plan_with(&local, &["declarations"], &mut web);
    // Assert
    assert_eq!(
        plan.web_changes,
        [
            declarations_change(
                "privacyPolicy",
                vec![field(
                    "privacyPolicy",
                    Some(POLICY),
                    Some("https://example.com/new-privacy")
                )]
            ),
            declarations_change("ads", vec![field("ads", None, Some("false"))]),
        ]
    );
    assert!(plan.by_hand.is_empty());
    assert!(plan.not_checked.is_empty());
    assert!(!plan.is_empty());
}

#[test]
fn plan_lists_each_login_that_differs_when_app_access_changes() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"declarations:\n  appAccess:\n    restricted: true\n    logins:\n      - name: Reviewer\n        username: review@example.com\n        instructions: Sign in with these details.\n      - name: Second\n        username: second@example.com\n        instructions: ''\n",
    )]);
    let mut web = holding(held_declarations());
    // Act
    let plan = plan_with(&local, &["declarations"], &mut web);
    // Assert
    assert_eq!(
        plan.web_changes,
        [declarations_change(
            "appAccess",
            vec![field("logins.second@example.com", None, Some("Second"))]
        )]
    );
}

#[test]
fn plan_lists_the_steps_by_hand_when_the_session_does_not_write_a_change() {
    // Arrange
    let (_dir, local) = tree(&[("app.yml", b"declarations:\n  ads: true\n")]);
    let mut web = holding(held_declarations());
    web.by_hand = vec!["ads"];
    // Act
    let plan = plan_with(&local, &["declarations"], &mut web);
    // Assert
    assert!(plan.web_changes.is_empty());
    assert_eq!(
        plan.by_hand,
        [ByHand {
            change: declarations_change("ads", vec![field("ads", Some("false"), Some("true"))]),
            step: ads_checklist(None),
        }]
    );
    assert!(plan.is_empty());
}

#[test]
fn plan_notes_the_parts_left_out_when_no_session_is_held() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"category: TOOLS\npricing: {}\ndeclarations:\n  ads: false\n",
    )]);
    // Act
    let plan = plan(
        PACKAGE,
        &local,
        &Remote::default(),
        &options(&["declarations", "settings", "pricing"]),
        None,
    )
    .unwrap();
    // Assert
    let reasons: Vec<(&str, &str)> = plan
        .not_checked
        .iter()
        .map(|line| (line.part.as_str(), line.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            (
                "settings",
                "needs a Play Console session (droidless auth login)"
            ),
            (
                "pricing",
                "droidless does not manage it in the Play Console yet"
            ),
            (
                "declarations",
                "needs a Play Console session (droidless auth login)"
            ),
        ]
    );
    assert_eq!(
        plan.notes,
        ["left out without a Play Console session: declarations, settings — droidless auth login"]
    );
    assert!(plan.web_changes.is_empty());
}

#[test]
fn plan_notes_type_and_managed_publishing_when_they_are_set() {
    // Arrange
    let (_dir, local) = tree(&[("app.yml", b"type: game\nmanagedPublishing: true\n")]);
    let mut web = holding(held_declarations());
    // Act
    let without = plan(
        PACKAGE,
        &local,
        &Remote::default(),
        &options(&["settings"]),
        None,
    )
    .unwrap();
    let with = plan_with(&local, &["settings"], &mut web);
    // Assert
    let m6b = NotChecked {
        part: "settings".to_owned(),
        reason: "droidless does not manage type and managedPublishing yet (M6b)".to_owned(),
        console: WebPart::Settings.console().to_owned(),
    };
    assert!(
        without.not_checked.contains(&m6b),
        "{:?}",
        without.not_checked
    );
    assert!(with.not_checked.contains(&m6b), "{:?}", with.not_checked);
    assert_eq!(with.not_checked.len(), 2);
    assert!(web.reads.is_empty());
}

#[test]
fn diff_lists_the_category_and_tags_when_the_settings_differ() {
    // Arrange
    let held = WebState::Settings(Settings {
        category: Some("TOOLS".to_owned()),
        tags: Some(vec!["weather".to_owned(), "agenda".to_owned()]),
    });
    let want = WebState::Settings(Settings {
        category: Some("TRAVEL_AND_LOCAL".to_owned()),
        tags: Some(vec!["agenda".to_owned(), "weather".to_owned()]),
    });
    // Act
    let changes = diff(&held, &want);
    // Assert
    assert_eq!(
        changes,
        [WebChange {
            part: WebPart::Settings,
            subject: "category".to_owned(),
            fields: vec![field("category", Some("TOOLS"), Some("TRAVEL_AND_LOCAL"))],
        }]
    );
}

#[test]
fn plan_sends_nothing_when_pull_then_push() {
    // Arrange
    let (dir, old) = tree(&[(
        "app.yml",
        b"package: com.example.app\ndeclarations:\n  ads: true\n  appAccess:\n    restricted: false\n",
    )]);
    let mut web = holding(held_declarations());
    let held = BTreeMap::from([(
        WebPart::Declarations,
        WebState::declarations(held_declarations()),
    )]);
    let pulled = pull_plan(
        PACKAGE,
        Some(&old),
        &Remote::default(),
        &Parts::only(&["declarations".to_owned()]).unwrap(),
        Some(&held),
    )
    .unwrap();
    let Some(Content::Bytes(bytes)) = pulled.target.app else {
        panic!(
            "expected app.yml to be written, got {:?}",
            pulled.target.app
        );
    };
    std::fs::write(dir.path().join("play/app.yml"), bytes).unwrap();
    let local = load(&dir.path().join("play")).unwrap().unwrap();
    // Act
    let plan = plan_with(&local, &["declarations"], &mut web);
    // Assert
    assert!(plan.web_changes.is_empty(), "{:?}", plan.web_changes);
    assert!(plan.by_hand.is_empty(), "{:?}", plan.by_hand);
    assert!(plan.is_empty());
}

#[test]
fn pull_keeps_password_secret_when_writing_declarations() {
    // Arrange
    let (_dir, old) = tree(&[(
        "app.yml",
        b"package: com.example.app\ndeclarations:\n  appAccess:\n    restricted: true\n    logins:\n      - name: Old name\n        username: review@example.com\n        passwordSecret: REVIEW_PASSWORD\n        instructions: Sign in with these details.\n  contentRating:\n    email: rating@example.com\n    category: GAME\n    answers: content-rating.yml\n",
    )]);
    let held = BTreeMap::from([(
        WebPart::Declarations,
        WebState::declarations(held_declarations()),
    )]);
    // Act
    let pulled = pull_plan(
        PACKAGE,
        Some(&old),
        &Remote::default(),
        &Parts::only(&["declarations".to_owned()]).unwrap(),
        Some(&held),
    )
    .unwrap();
    // Assert
    assert_eq!(
        pulled.items,
        [crate::PullItem {
            path: "play/app.yml".to_owned(),
            action: Action::Update,
            part: Part::Details,
            web: Some(WebPart::Declarations),
        }]
    );
    let Some(Content::Bytes(bytes)) = pulled.target.app else {
        panic!("expected app.yml to be written");
    };
    let app = AppFile::parse(std::str::from_utf8(&bytes).unwrap(), "app.yml").unwrap();
    let declarations = app.declarations.unwrap();
    assert_eq!(
        declarations.app_access.unwrap().logins,
        [reviewer("Reviewer", Some("REVIEW_PASSWORD"))]
    );
    assert_eq!(declarations.privacy_policy.as_deref(), Some(POLICY));
    assert_eq!(
        declarations.content_rating.unwrap().email,
        "rating@example.com"
    );
}

#[test]
fn render_prints_web_changes_after_api_changes_when_both_exist() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.changes.push(StoreChange {
        action: Action::Update,
        part: Part::Details,
        subject: "app.yml".to_owned(),
        fields: vec![field(
            "contactEmail",
            Some("a@example.com"),
            Some("b@example.com"),
        )],
    });
    plan.web_changes.push(declarations_change(
        "ads",
        vec![field("ads", None, Some("false"))],
    ));
    plan.by_hand.push(ByHand {
        change: declarations_change("news", vec![field("news", None, Some("true"))]),
        step: ads_checklist(None),
    });
    // Act
    let text = render(&plan, RenderOptions::default());
    // Assert
    let expected = [
        "Changes to com.example.app:",
        "~ details app.yml",
        "    contactEmail: \"a@example.com\" -> \"b@example.com\"",
        "~ declarations ads",
        "    ads: (none) -> \"false\"",
        "By hand in the Play Console (droidless does not write these):",
        "  declarations news",
        "    news: (none) -> \"true\"",
        &format!("    {}", ads_checklist(None).instructions()),
        "The commit sends these changes to review.",
    ];
    assert_eq!(text, expected.join("\n"));
}

#[test]
fn render_lists_the_web_changes_when_the_plan_holds_only_those() {
    // Arrange
    let mut plan = StorePlan::new(PACKAGE);
    plan.web_changes.push(declarations_change(
        "ads",
        vec![field("ads", None, Some("false"))],
    ));
    // Act
    let text = render(
        &plan,
        RenderOptions {
            dry_run: true,
            hold_review: false,
        },
    );
    // Assert
    assert_eq!(
        text,
        "Changes to com.example.app:\n~ declarations ads\n    ads: (none) -> \"false\"\nDry run: nothing was sent."
    );
}

fn push_only_declarations(
    local: &PlayDir,
    web: &mut FakeWeb,
    dry_run: bool,
) -> Result<crate::Pushed> {
    let transport = std::sync::Arc::new(droidless_http::testing::ScriptedTransport::new());
    let play = play_over(&transport);
    let options = PushOptions {
        parts: Parts::only(&["declarations".to_owned()]).unwrap(),
        prune: false,
        dry_run,
        commit: droidless_play::CommitOptions::default(),
        workers: 1,
    };
    push(
        &play,
        PACKAGE,
        local,
        &options,
        &mut |_plan: &StorePlan| Ok(true),
        &droidless_testkit::SequenceRandom::new(),
        Some(web),
    )
}

#[test]
fn push_writes_each_web_change_when_only_declarations_differ() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"declarations:\n  privacyPolicy: https://example.com/new-privacy\n  ads: false\n  news: true\n",
    )]);
    let mut web = holding(Declarations::default());
    web.by_hand = vec!["news"];
    // Act
    let pushed = push_only_declarations(&local, &mut web, false).unwrap();
    // Assert
    assert_eq!(web.written, ["privacyPolicy", "ads"]);
    assert_eq!(pushed.web_sent, 2);
    assert!(!pushed.committed);
    assert_eq!(pushed.plan.by_hand.len(), 1);
}

#[test]
fn push_writes_nothing_to_the_console_when_dry_run() {
    // Arrange
    let (_dir, local) = tree(&[("app.yml", b"declarations:\n  ads: false\n")]);
    let mut web = holding(Declarations::default());
    // Act
    let pushed = push_only_declarations(&local, &mut web, true).unwrap();
    // Assert
    assert!(web.written.is_empty());
    assert_eq!(pushed.web_sent, 0);
    assert_eq!(pushed.plan.web_changes.len(), 1);
}

#[test]
fn push_names_the_changes_that_landed_when_the_second_write_fails() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"declarations:\n  privacyPolicy: https://example.com/new-privacy\n  ads: false\n  governmentApp: false\n",
    )]);
    let mut web = holding(Declarations::default());
    web.fails = Some("ads");
    // Act
    let error = push_only_declarations(&local, &mut web, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.to_string(),
        "[web] declarations privacyPolicy was saved in the Play Console, but Google asked to \
         confirm the sign-in under --no-input — run droidless auth login"
    );
    assert_eq!(web.written, ["privacyPolicy"]);
}

#[test]
fn push_names_the_change_that_may_have_landed_when_its_write_fails_after_the_save() {
    // Arrange
    let (_dir, local) = tree(&[(
        "app.yml",
        b"declarations:\n  privacyPolicy: https://example.com/new-privacy\n  ads: false\n",
    )]);
    let mut web = holding(Declarations::default());
    web.fails = Some("ads");
    web.saved_then_failed = true;
    // Act
    let error = push_only_declarations(&local, &mut web, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.to_string(),
        "[web] declarations privacyPolicy was saved in the Play Console and declarations ads may \
         have landed, but Google asked to confirm the sign-in under --no-input — run droidless \
         auth login"
    );
}

/// What the Console holds when its financial features are choices droidless cannot name.
fn unnamed_features() -> WebState {
    WebState::Declarations(
        Declarations {
            privacy_policy: Some(POLICY.to_owned()),
            ..Declarations::default()
        },
        Unnamed::from([("financialFeatures".to_owned(), "ids 131, 135".to_owned())]),
    )
}

#[test]
fn diff_shows_what_the_console_holds_when_it_holds_choices_droidless_cannot_name() {
    // Arrange
    let want = WebState::declarations(Declarations {
        privacy_policy: Some(POLICY.to_owned()),
        financial_features: Some(Vec::new()),
        ..Declarations::default()
    });
    // Act
    let changes = diff(&unnamed_features(), &want);
    // Assert
    assert_eq!(
        changes,
        [declarations_change(
            "financialFeatures",
            vec![field(
                "financialFeatures",
                Some("set in the Console (ids 131, 135)"),
                Some("none")
            )]
        )]
    );
}

#[test]
fn pull_keeps_local_features_and_notes_them_when_the_console_holds_unnamed_choices() {
    // Arrange
    let (_dir, old) = tree(&[(
        "app.yml",
        b"package: com.example.app\ndeclarations:\n  financialFeatures: []\n",
    )]);
    let held = BTreeMap::from([(WebPart::Declarations, unnamed_features())]);
    // Act
    let pulled = pull_plan(
        PACKAGE,
        Some(&old),
        &Remote::default(),
        &Parts::only(&["declarations".to_owned()]).unwrap(),
        Some(&held),
    )
    .unwrap();
    // Assert
    let Some(Content::Bytes(bytes)) = pulled.target.app else {
        panic!("expected app.yml to be written");
    };
    let app = AppFile::parse(std::str::from_utf8(&bytes).unwrap(), "app.yml").unwrap();
    let declarations = app.declarations.unwrap();
    assert_eq!(declarations.financial_features, Some(Vec::new()));
    assert_eq!(declarations.privacy_policy.as_deref(), Some(POLICY));
    assert_eq!(
        pulled.notes,
        [
            "play/app.yml keeps its financialFeatures: the Play Console holds choices droidless \
             cannot name (ids 131, 135)"
        ]
    );
}

/// Pulls `held` settings into a project whose `app.yml` is `app_yml`, and gives the `app.yml` it
/// would write, or `None` when it would not change.
fn pulled_settings(app_yml: &[u8], held: Settings) -> Option<AppFile> {
    let (_dir, old) = tree(&[("app.yml", app_yml)]);
    let held = BTreeMap::from([(WebPart::Settings, WebState::Settings(held))]);
    let pulled = pull_plan(
        PACKAGE,
        Some(&old),
        &Remote::default(),
        &Parts::only(&["settings".to_owned()]).unwrap(),
        Some(&held),
    )
    .unwrap();
    match pulled.target.app {
        Some(Content::Bytes(bytes)) => {
            Some(AppFile::parse(std::str::from_utf8(&bytes).unwrap(), "app.yml").unwrap())
        }
        _ => None,
    }
}

#[test]
fn pull_writes_the_category_and_tags_when_the_console_holds_them() {
    // Arrange
    let held = Settings {
        category: Some("TRAVEL_AND_LOCAL".to_owned()),
        tags: Some(vec!["maps-and-navigation".to_owned(), "weather".to_owned()]),
    };
    // Act
    let app = pulled_settings(b"package: com.example.app\n", held).unwrap();
    // Assert
    assert_eq!(app.category.as_deref(), Some("TRAVEL_AND_LOCAL"));
    assert_eq!(
        app.tags,
        Some(vec!["maps-and-navigation".to_owned(), "weather".to_owned()])
    );
}

#[test]
fn pull_leaves_tags_out_when_the_console_holds_none_and_app_yml_lists_none() {
    // Arrange
    let held = Settings {
        category: Some("TOOLS".to_owned()),
        tags: Some(Vec::new()),
    };
    // Act
    let app = pulled_settings(b"package: com.example.app\n", held).unwrap();
    // Assert
    assert_eq!(app.category.as_deref(), Some("TOOLS"));
    assert_eq!(app.tags, None);
}
