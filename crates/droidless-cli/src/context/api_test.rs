use std::sync::Arc;

use droidless_core::Secret;
use droidless_google_auth::Origin;
use droidless_http::{Method, Request, Url};
use droidless_play::generated::edits;
use droidless_secrets::SecretStore;
use droidless_testkit::{RecordingSleeper, ScriptedTransport, service_account_json};
use serde_json::json;

use crate::cli::GlobalArgs;
use crate::context::tests::{Home, entry, global, with_context, with_context_seams};
use crate::home;

const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";

#[test]
fn credential_is_found_in_the_variable_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::with_vars(
        &[],
        &[
            ("DROIDLESS_NO_SECRET_STORE", "1"),
            (
                "DROIDLESS_SERVICE_ACCOUNT",
                &service_account_json("bot@p1.iam.gserviceaccount.com"),
            ),
        ],
    );
    // Act
    let ((origin, opened), _) = with_context(&home, &global(), "secrets list", |context| {
        let origin = context.credential().map(|chosen| chosen.origin);
        (origin, context.opened.get().is_some())
    });
    // Assert
    assert_eq!(origin.unwrap(), Origin::Environment);
    assert!(!opened, "a store was opened");
}

#[test]
fn credential_is_no_api_credential_when_the_secret_store_is_closed_and_no_variable_is_set() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_NO_SECRET_STORE", "1")]);
    let mut global = global();
    global.developer = Some("123".to_owned());
    // Act
    let (chosen, _) = with_context(&home, &global, "secrets list", |context| {
        context.credential().map(drop)
    });
    // Assert
    let error = chosen.unwrap_err();
    assert_eq!(error.exit_code(), 20);
    assert!(
        error
            .cause()
            .starts_with("there is no API credential for developer 123"),
        "{error}"
    );
}

#[test]
fn credential_is_the_stored_service_account_of_the_developer_when_no_variable_is_set() {
    // Arrange
    let home = Home::new(&[]);
    let json = Secret::from(service_account_json("bot@p1.iam.gserviceaccount.com"));
    home.system
        .put(&entry("DROIDLESS_SERVICE_ACCOUNT@123"), &json)
        .unwrap();
    let mut global = global();
    global.developer = Some("123".to_owned());
    // Act
    let (chosen, _) = with_context(&home, &global, "secrets list", |context| {
        context.api().map(|client| client.identity().identity)
    });
    // Assert
    assert_eq!(chosen.unwrap(), "bot@p1.iam.gserviceaccount.com");
}

#[test]
fn cloud_login_is_the_access_token_variable_when_it_is_set() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_GCLOUD_ACCESS_TOKEN", "ya29.given")]);
    // Act
    let (login, _) = with_context(&home, &global(), "secrets list", |context| {
        context
            .cloud_login()
            .map(|client| client.map(|client| client.identity().kind))
    });
    // Assert
    assert_eq!(login.unwrap(), Some("access-token"));
}

#[test]
fn cloud_login_is_none_when_there_is_no_login() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let (login, _) = with_context(&home, &global(), "secrets list", |context| {
        context.cloud_login().map(|client| client.is_some())
    });
    // Assert
    assert!(!login.unwrap());
}

/// One GET through the command's transport, whose base is the seams' scripted one.
fn send_once(verbose: bool) -> (Vec<Request>, String) {
    let home = Home::new(&[]);
    let scripted = Arc::new(ScriptedTransport::new());
    scripted.then_json(503, serde_json::json!({}));
    let mut seams = home.seams();
    seams.transport = Some(scripted.clone());
    let mut global = global();
    global.verbose = verbose;
    let request = Request::new(
        Method::Get,
        Url::parse("https://androidpublisher.googleapis.com/androidpublisher/v3/x").unwrap(),
    );
    let (_, messages) = with_context_seams(&home, &global, "secrets list", seams, |context| {
        context.transport().unwrap().send(&request).unwrap();
    });
    (scripted.sent(), messages)
}

#[test]
fn transport_traces_to_the_messages_when_verbose() {
    // Arrange / Act
    let (_, verbose) = send_once(true);
    let (_, quiet) = send_once(false);
    // Assert
    assert!(verbose.contains("> GET "), "{verbose}");
    assert!(!quiet.contains("> GET "), "{quiet}");
}

#[test]
fn transport_sends_once_when_the_seams_transport_answers_503() {
    // Arrange / Act
    let (sent, _) = send_once(false);
    // Assert
    assert_eq!(sent.len(), 1);
}

/// A project directory holding `files`, and the global options pointing at it.
fn project_global(files: &[(&str, &str)]) -> (tempfile::TempDir, GlobalArgs) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let mut global = global();
    global.project = Some(dir.path().to_path_buf());
    (dir, global)
}

#[test]
fn require_app_is_a_usage_error_naming_both_files_when_none_names_an_app() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, global) = project_global(&[]);
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    let error = app.unwrap_err();
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] which app is this for? — pass --app <package>, or set package in droidless.yml \
         or play/app.yml"
    );
}

#[test]
fn require_app_reads_droidless_yml_when_no_app_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, global) = project_global(&[("droidless.yml", "package: com.example.app\n")]);
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    assert_eq!(app.unwrap(), "com.example.app");
}

#[test]
fn require_app_reads_play_app_yml_when_droidless_yml_names_no_package() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, global) = project_global(&[
        ("droidless.yml", "jdk: 17\n"),
        ("play/app.yml", "package: com.example.other\n"),
    ]);
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    assert_eq!(app.unwrap(), "com.example.other");
}

#[test]
fn require_app_is_a_config_error_when_the_two_files_disagree() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, global) = project_global(&[
        ("droidless.yml", "package: com.example.a\n"),
        ("play/app.yml", "package: com.example.b\n"),
    ]);
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    let error = app.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] droidless.yml is for com.example.a but play/app.yml is for com.example.b — \
         make both name the same package"
    );
}

#[test]
fn require_app_refuses_a_name_that_is_not_a_package_when_a_file_names_it() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, global) = project_global(&[("droidless.yml", "package: nope\n")]);
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    assert_eq!(
        app.unwrap_err().to_string(),
        "[usage] nope is not a package name — pass the package name, such as com.example.app"
    );
}

#[test]
fn listing_app_is_a_usage_error_when_app_differs_from_play_app_yml() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, mut global) = project_global(&[("play/app.yml", "package: com.example.b\n")]);
    global.app = Some("com.example.a".to_owned());
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        let file = droidless_manifest::load_app(&context.play_dir().unwrap())
            .unwrap()
            .unwrap();
        context.listing_app(Some(&file))
    });
    // Assert
    let error = app.unwrap_err();
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] play/app.yml is for com.example.b, not com.example.a — pass --app \
         com.example.b, or change package in play/app.yml"
    );
}

#[test]
fn listing_app_is_the_app_when_app_yml_names_the_same_package() {
    // Arrange
    let home = Home::new(&[]);
    let (_dir, mut global) = project_global(&[("play/app.yml", "package: com.example.a\n")]);
    global.app = Some("com.example.a".to_owned());
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        let file = droidless_manifest::load_app(&context.play_dir().unwrap())
            .unwrap()
            .unwrap();
        context.listing_app(Some(&file))
    });
    // Assert
    assert_eq!(app.unwrap(), "com.example.a");
}

#[test]
fn project_file_ignores_droidless_yml_in_the_source_when_config_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("app");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("droidless.yml"),
        "package: com.example.source\n",
    )
    .unwrap();
    let overlay = dir.path().join("shop.yml");
    std::fs::write(
        &overlay,
        "type: gradle\npackage: com.example.app\nsource: app\ndir: mobile\n",
    )
    .unwrap();
    let mut global = global();
    global.config = Some(overlay.clone());
    // Act
    let (found, _) = with_context(&home, &global, "secrets list", |context| {
        let package = context
            .project_file()
            .map(|file| file.and_then(|file| file.package.clone()));
        (
            package,
            context.project_dir(),
            context.play_dir(),
            context.work_copy(),
            context.dirs.cache.clone(),
        )
    });
    // Assert
    let (package, project, play, work, cache) = found;
    let expected = cache.join("work").join("shop");
    assert_eq!(package.unwrap().as_deref(), Some("com.example.app"));
    assert_eq!(project.unwrap(), expected.join("mobile"));
    assert_eq!(play.unwrap(), dir.path().join("play"));
    assert_eq!(work.unwrap(), Some(expected));
}

#[test]
fn require_app_is_the_package_when_given_one() {
    // Arrange
    let home = Home::new(&[]);
    let mut global = global();
    global.app = Some("com.example.app_2".to_owned());
    // Act
    let (app, _) = with_context(&home, &global, "secrets list", |context| {
        context.require_app().map(str::to_owned)
    });
    // Assert
    assert_eq!(app.unwrap(), "com.example.app_2");
}

#[test]
fn require_app_refuses_a_name_that_is_not_a_package_when_given_one() {
    // Arrange
    let home = Home::new(&[]);
    let names = [
        "..",
        "com",
        "a b.c",
        "com.example/x",
        "1com.x",
        "com..x",
        "com.x.",
        "com.1x",
    ];
    // Act
    let refused: Vec<(String, String)> = names
        .iter()
        .map(|name| {
            let mut global = global();
            global.app = Some((*name).to_owned());
            let (app, _) = with_context(&home, &global, "secrets list", |context| {
                context.require_app().map(str::to_owned)
            });
            let error = app.unwrap_err();
            (error.exit_code().to_string(), error.to_string())
        })
        .collect();
    // Assert
    let expected: Vec<(String, String)> = names
        .iter()
        .map(|name| {
            (
                "64".to_owned(),
                format!(
                    "[usage] {name} is not a package name — pass the package name, such as \
                     com.example.app"
                ),
            )
        })
        .collect();
    assert_eq!(refused, expected);
}

#[test]
fn require_app_refusal_has_one_dash_and_one_line_when_the_name_holds_a_dash_or_a_newline() {
    // Arrange
    let home = Home::new(&[]);
    let names = ["com.x — fix", "com.x\nfix"];
    // Act
    let refused: Vec<String> = names
        .iter()
        .map(|name| {
            let mut global = global();
            global.app = Some((*name).to_owned());
            let (app, _) = with_context(&home, &global, "secrets list", |context| {
                context.require_app().map(str::to_owned)
            });
            app.unwrap_err().to_string()
        })
        .collect();
    // Assert
    assert_eq!(
        refused,
        [
            "[usage] com.x; fix is not a package name — pass the package name, such as \
             com.example.app",
            "[usage] com.x fix is not a package name — pass the package name, such as \
             com.example.app",
        ]
    );
}

#[test]
fn play_sends_with_the_commands_credential_and_sleeps_through_its_sleeper_when_asked() {
    // Arrange
    let home = Home::with_vars(
        &[],
        &[(
            "DROIDLESS_SERVICE_ACCOUNT",
            &service_account_json("bot@p1.iam.gserviceaccount.com"),
        )],
    );
    let scripted = Arc::new(ScriptedTransport::new());
    scripted.then_json(200, json!({"access_token": "ya29.abc", "expires_in": 3599}));
    scripted.then_json(200, json!({"id": "e1"}));
    let sleeper = Arc::new(RecordingSleeper::new());
    let mut seams = home.seams();
    seams.transport = Some(scripted.clone());
    seams.sleeper = sleeper.clone();
    // Act
    let (edit, _) = with_context_seams(&home, &global(), "secrets list", seams, |context| {
        let play = context.play()?;
        play.sleeper().sleep(std::time::Duration::from_secs(2));
        play.call(edits::get("com.example.app", "e1")?)
    });
    // Assert
    assert_eq!(edit.unwrap().id.as_deref(), Some("e1"));
    let sent = scripted.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].url.path(), format!("{EDITS}/e1"));
    assert_eq!(sleeper.slept(), [std::time::Duration::from_secs(2)]);
}

#[test]
fn calls_names_every_request_but_the_token_requests_when_a_home_runs_play_commands() {
    // Arrange
    let home = home::Home::new(&[]).with_play();
    home.edit("e1");
    let token = json!({"access_token": "ya29.again", "expires_in": 3599});
    // Act
    let opened = home.run(&["api", "POST", EDITS], false);
    home.transport.then_json(200, token.clone());
    home.empty(204);
    let deleted = home.run(&["api", "DELETE", &format!("{EDITS}/e1"), "--yes"], false);
    home.transport.then_json(200, token);
    home.answer(404, json!({"error": {"status": "NOT_FOUND"}}));
    let read = home.run(&["api", "GET", &format!("{EDITS}/e1?fields=id")], false);
    // Assert
    assert_eq!(opened.code, 0, "{}", opened.messages);
    assert_eq!(
        opened.json(),
        json!({"id": "e1", "expiryTimeSeconds": "1700003600"})
    );
    assert_eq!(deleted.code, 0, "{}", deleted.messages);
    assert_eq!(read.code, 20, "{}", read.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("DELETE {EDITS}/e1"),
            format!("GET {EDITS}/e1?fields=id"),
        ]
    );
    assert_eq!(home.transport.sent().len(), 6);
}
