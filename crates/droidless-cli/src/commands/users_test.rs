use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const USERS: &str = "/androidpublisher/v3/developers/123/users";
const GRANTS: &str = "/androidpublisher/v3/developers/123/users/a%40b.example/grants";
const GRANT: &str = "/androidpublisher/v3/developers/123/users/a%40b.example/grants/com.example";
const ONE: &str = "/androidpublisher/v3/developers/123/users/a%40b.example";

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--developer", "123"];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

/// The JSON bodies sent with `method`.
fn bodies(home: &Home, method: Method) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == method)
        .filter_map(|request| match &request.body {
            Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// A home whose `users.list` answers one page with `users`.
fn listing(users: Value) -> Home {
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"users": users}));
    home
}

fn user(permissions: &[&str]) -> Value {
    json!({
        "name": "developers/123/users/a@b.example",
        "email": "a@b.example",
        "developerAccountPermissions": permissions,
    })
}

#[test]
fn users_list_prints_every_user_when_there_are_two_pages() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"users": [{"email": "a@b.example"}], "nextPageToken": "p2"}),
    );
    home.answer(200, json!({"users": [{"email": "c@b.example"}]}));
    // Act
    let ran = run(&home, &["users", "list", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "users": [{"email": "a@b.example"}, {"email": "c@b.example"}],
        })
    );
    assert_eq!(
        home.calls(),
        [format!("GET {USERS}"), format!("GET {USERS}?pageToken=p2")]
    );
}

#[test]
fn users_show_prints_the_user_when_the_address_differs_only_in_case() {
    // Arrange
    let home = listing(json!([user(&["CAN_SEE_ALL_APPS"])]));
    // Act
    let ran = run(&home, &["users", "show", "A@B.example", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json(), user(&["CAN_SEE_ALL_APPS"]));
}

#[test]
fn users_show_is_exit_20_when_the_address_has_no_access() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = run(&home, &["users", "show", "z@b.example"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] z@b.example has no access to developer 123 — \
             invite them with droidless users invite"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn users_invite_sends_the_permissions_and_the_expiry_when_given_them() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, user(&["CAN_SEE_ALL_APPS"]));
    // Act
    let ran = run(
        &home,
        &[
            "users",
            "invite",
            "a@b.example",
            "--permission",
            "can_see_all_apps",
            "--permission",
            "CAN_SEE_ALL_APPS",
            "--expires",
            "2027-01-15",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        bodies(&home, Method::Post).last().unwrap(),
        &json!({
            "email": "a@b.example",
            "developerAccountPermissions": ["CAN_SEE_ALL_APPS"],
            "expirationTime": "2027-01-15T00:00:00Z",
        })
    );
    assert_eq!(home.calls(), [format!("POST {USERS}")]);
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "email": "a@b.example",
            "changed": true,
            "dryRun": false,
            "user": user(&["CAN_SEE_ALL_APPS"]),
        })
    );
}

#[test]
fn users_invite_prints_the_body_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &["users", "invite", "a@b.example", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "email": "a@b.example",
            "changed": false,
            "dryRun": true,
            "user": {"email": "a@b.example"},
        })
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn users_invite_is_a_usage_error_naming_the_permission_when_it_is_unknown() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let unknown = run(
        &home,
        &["users", "invite", "a@b.example", "--permission", "CAN_FLY"],
    );
    let unspecified = run(
        &home,
        &[
            "users",
            "invite",
            "a@b.example",
            "--permission",
            "DEVELOPER_LEVEL_PERMISSION_UNSPECIFIED",
        ],
    );
    let date = run(
        &home,
        &["users", "invite", "a@b.example", "--expires", "soon"],
    );
    // Assert
    assert_eq!(unknown.code, 64, "{}", unknown.messages);
    assert!(
        unknown.messages.contains(
            "[usage] CAN_FLY is not a permission Google knows — see droidless users --help"
        ),
        "{}",
        unknown.messages
    );
    assert_eq!(unspecified.code, 64);
    assert_eq!(date.code, 64);
    assert!(date.messages.contains("soon"), "{}", date.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn users_update_sends_the_update_mask_when_permissions_change() {
    // Arrange
    let home = listing(json!([user(&["CAN_SEE_ALL_APPS"])]));
    home.answer(
        200,
        user(&["CAN_SEE_ALL_APPS", "CAN_REPLY_TO_REVIEWS_GLOBAL"]),
    );
    // Act
    let ran = run(
        &home,
        &[
            "users",
            "update",
            "a@b.example",
            "--permission",
            "CAN_SEE_ALL_APPS",
            "--permission",
            "CAN_REPLY_TO_REVIEWS_GLOBAL",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {USERS}"),
            format!("PATCH {ONE}?updateMask=developerAccountPermissions"),
        ]
    );
    assert_eq!(
        bodies(&home, Method::Patch),
        [json!({
            "developerAccountPermissions": ["CAN_SEE_ALL_APPS", "CAN_REPLY_TO_REVIEWS_GLOBAL"],
        })]
    );
    assert_eq!(ran.json()["changed"], json!(true));
}

#[test]
fn users_update_sends_nothing_when_nothing_differs() {
    // Arrange
    let home = listing(json!([user(&["CAN_SEE_ALL_APPS"])]));
    // Act
    let ran = run(
        &home,
        &[
            "users",
            "update",
            "a@b.example",
            "--permission",
            "CAN_SEE_ALL_APPS",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], json!(false));
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_update_sends_nothing_when_google_writes_the_same_expiry_another_way() {
    // Arrange
    let mut held = user(&["CAN_SEE_ALL_APPS"]);
    held["expirationTime"] = json!("2027-01-31T00:00:00.000Z");
    let home = listing(json!([held]));
    // Act
    let ran = run(
        &home,
        &[
            "users",
            "update",
            "a@b.example",
            "--expires",
            "2027-01-31",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], json!(false));
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_update_is_a_usage_error_when_it_changes_nothing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["users", "update", "a@b.example"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn users_update_is_exit_23_and_sends_nothing_when_it_drops_a_permission_under_no_input() {
    // Arrange
    let home = listing(json!([user(&[
        "CAN_SEE_ALL_APPS",
        "CAN_MANAGE_ORDERS_GLOBAL"
    ])]));
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--developer",
            "123",
            "users",
            "update",
            "a@b.example",
            "--permission",
            "CAN_SEE_ALL_APPS",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Remove CAN_MANAGE_ORDERS_GLOBAL from a@b.example?"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_remove_asks_then_deletes_when_confirmed() {
    // Arrange
    let home = listing(json!([user(&[])]));
    home.empty(204);
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "users",
            "remove",
            "a@b.example",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {USERS}"), format!("DELETE {ONE}")]
    );
    assert_eq!(
        ran.json(),
        json!({"developer": "123", "email": "a@b.example", "changed": true, "dryRun": false})
    );
}

#[test]
fn users_remove_deletes_the_address_google_returned_when_typed_in_other_capitals() {
    // Arrange
    let home = listing(
        json!([{"name": "developers/123/users/someone@x.example", "email": "someone@x.example"}]),
    );
    home.empty(204);
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "users",
            "remove",
            "Someone@X.example",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {USERS}"),
            format!("DELETE {USERS}/someone%40x.example")
        ]
    );
    assert_eq!(ran.json()["changed"], json!(true));
}

#[test]
fn users_remove_sends_nothing_and_exits_0_when_the_address_has_no_access() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "users",
            "remove",
            "nobody@x.example",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"developer": "123", "email": "nobody@x.example", "changed": false, "dryRun": false})
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_remove_sends_nothing_when_declined() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = home.run_typing(
        &[
            "--developer",
            "123",
            "users",
            "remove",
            "a@b.example",
            "--json",
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Remove a@b.example from developer 123? They lose access to every app."),
        "{}",
        ran.messages
    );
    assert_eq!(ran.json()["changed"], json!(false));
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_remove_deletes_nothing_when_dry_run() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = run(
        &home,
        &["users", "remove", "a@b.example", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"developer": "123", "email": "a@b.example", "changed": false, "dryRun": true})
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_commands_send_nothing_when_the_developer_or_address_would_move_the_path() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let attempts: [&[&str]; 6] = [
        &["--developer", "1/../2", "users", "list"],
        &["--developer", "1/../2", "users", "remove", "a@b.example"],
        &["--developer", "123", "users", "show", "a/b@x.example"],
        &["--developer", "123", "users", "invite", "a/b@x.example"],
        &[
            "--developer",
            "123",
            "users",
            "update",
            "a/b@x.example",
            "--expires",
            "2027-01-15",
        ],
        &["--developer", "123", "users", "remove", "a/b@x.example"],
    ];
    // Act
    let codes: Vec<u8> = attempts
        .iter()
        .map(|args| home.run(args, false).code)
        .collect();
    // Assert
    assert_eq!(codes, [64; 6]);
    assert!(home.transport.sent().is_empty());
}

/// A user with one grant, for `com.example`, of `permissions`.
fn granted(permissions: &[&str]) -> Value {
    json!({
        "email": "a@b.example",
        "grants": [
            {
                "name": "developers/123/users/a@b.example/grants/com.other",
                "packageName": "com.other",
                "appLevelPermissions": ["CAN_ACCESS_APP"],
            },
            {
                "name": "developers/123/users/a@b.example/grants/com.example",
                "packageName": "com.example",
                "appLevelPermissions": permissions,
            },
        ],
    })
}

fn grants(home: &Home, verb: &str, extra: &[&str]) -> Ran {
    let mut args = vec![
        "--app",
        "com.example",
        "users",
        "grants",
        verb,
        "a@b.example",
    ];
    args.extend_from_slice(extra);
    run(home, &args)
}

#[test]
fn grants_set_creates_the_grant_when_the_user_has_none_for_the_app() {
    // Arrange
    let home = listing(json!([user(&[])]));
    home.answer(200, json!({"packageName": "com.example"}));
    // Act
    let ran = grants(
        &home,
        "set",
        &[
            "--permission",
            "can_access_app",
            "--permission",
            "CAN_REPLY_TO_REVIEWS",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {USERS}"), format!("POST {GRANTS}")]
    );
    assert_eq!(
        bodies(&home, Method::Post),
        [json!({
            "packageName": "com.example",
            "appLevelPermissions": ["CAN_ACCESS_APP", "CAN_REPLY_TO_REVIEWS"],
        })]
    );
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "email": "a@b.example",
            "packageName": "com.example",
            "appLevelPermissions": ["CAN_ACCESS_APP", "CAN_REPLY_TO_REVIEWS"],
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn grants_set_asks_then_patches_when_it_drops_a_permission() {
    // Arrange
    let home = listing(json!([granted(&[
        "CAN_ACCESS_APP",
        "CAN_REPLY_TO_REVIEWS"
    ])]));
    home.answer(200, json!({"packageName": "com.example"}));
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "--app",
            "com.example",
            "users",
            "grants",
            "set",
            "a@b.example",
            "--permission",
            "CAN_ACCESS_APP",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {USERS}"),
            format!("PATCH {GRANT}?updateMask=appLevelPermissions")
        ]
    );
    assert_eq!(
        bodies(&home, Method::Patch),
        [json!({"appLevelPermissions": ["CAN_ACCESS_APP"]})]
    );
    assert_eq!(ran.json()["changed"], json!(true));
}

#[test]
fn grants_set_is_exit_23_and_sends_nothing_when_it_drops_a_permission_under_no_input() {
    // Arrange
    let home = listing(json!([granted(&[
        "CAN_ACCESS_APP",
        "CAN_REPLY_TO_REVIEWS"
    ])]));
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--developer",
            "123",
            "--app",
            "com.example",
            "users",
            "grants",
            "set",
            "a@b.example",
            "--permission",
            "CAN_ACCESS_APP",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Remove CAN_REPLY_TO_REVIEWS from a@b.example for com.example?"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn grants_set_sends_nothing_when_the_permissions_already_match() {
    // Arrange
    let home = listing(json!([granted(&[
        "CAN_REPLY_TO_REVIEWS",
        "CAN_ACCESS_APP"
    ])]));
    // Act
    let ran = grants(
        &home,
        "set",
        &[
            "--permission",
            "CAN_ACCESS_APP",
            "--permission",
            "CAN_REPLY_TO_REVIEWS",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
    assert_eq!(ran.json()["changed"], json!(false));
    assert_eq!(
        ran.json()["appLevelPermissions"],
        json!(["CAN_REPLY_TO_REVIEWS", "CAN_ACCESS_APP"])
    );
}

#[test]
fn grants_set_sends_no_write_when_dry_run() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = grants(
        &home,
        "set",
        &["--permission", "CAN_ACCESS_APP", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
    assert_eq!(ran.json()["dryRun"], json!(true));
    assert_eq!(ran.json()["changed"], json!(false));
}

#[test]
fn grants_set_is_a_usage_error_naming_the_permission_when_it_is_unknown() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let unknown = grants(&home, "set", &["--permission", "CAN_FLY"]);
    let developer_level = grants(&home, "set", &["--permission", "CAN_SEE_ALL_APPS"]);
    // Assert
    assert_eq!(unknown.code, 64, "{}", unknown.messages);
    assert!(
        unknown.messages.contains(
            "[usage] CAN_FLY is not a permission Google knows — see droidless users grants --help"
        ),
        "{}",
        unknown.messages
    );
    assert_eq!(developer_level.code, 64);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn grants_set_is_exit_20_when_the_user_has_no_access_to_the_developer() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = run(
        &home,
        &[
            "--app",
            "com.example",
            "users",
            "grants",
            "set",
            "z@b.example",
            "--permission",
            "CAN_ACCESS_APP",
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[account] z@b.example has no access to developer 123"),
        "{}",
        ran.messages
    );
}

#[test]
fn grants_help_lists_the_app_level_permissions_when_asked() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let group = run(&home, &["users", "grants", "--help"]);
    let set = run(&home, &["users", "grants", "set", "--help"]);
    // Assert
    for ran in [group, set] {
        assert_eq!(ran.code, 0, "{}", ran.messages);
        assert!(ran.out.contains("CAN_REPLY_TO_REVIEWS"), "{}", ran.out);
        assert!(!ran.out.contains("CAN_SEE_ALL_APPS"), "{}", ran.out);
    }
}

#[test]
fn grants_remove_asks_then_deletes_when_confirmed() {
    // Arrange
    let home = listing(json!([granted(&["CAN_ACCESS_APP"])]));
    home.empty(204);
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "--app",
            "com.example",
            "users",
            "grants",
            "remove",
            "a@b.example",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {USERS}"), format!("DELETE {GRANT}")]
    );
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "email": "a@b.example",
            "packageName": "com.example",
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn grants_remove_is_exit_23_and_sends_nothing_when_no_input_is_set() {
    // Arrange
    let home = listing(json!([granted(&["CAN_ACCESS_APP"])]));
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--developer",
            "123",
            "--app",
            "com.example",
            "users",
            "grants",
            "remove",
            "a@b.example",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Remove a@b.example's access to com.example?"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn grants_remove_is_exit_0_and_unchanged_when_the_user_has_no_grant_for_the_app() {
    // Arrange
    let home = listing(json!([user(&[])]));
    // Act
    let ran = grants(&home, "remove", &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
    assert_eq!(ran.json()["changed"], json!(false));
}

#[test]
fn grants_remove_sends_nothing_when_dry_run() {
    // Arrange
    let home = listing(json!([granted(&["CAN_ACCESS_APP"])]));
    // Act
    let ran = grants(&home, "remove", &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "developer": "123",
            "email": "a@b.example",
            "packageName": "com.example",
            "changed": false,
            "dryRun": true,
        })
    );
    assert_eq!(home.calls(), [format!("GET {USERS}")]);
}

#[test]
fn users_writes_use_the_address_google_returned_when_the_typed_one_differs_in_case() {
    // Arrange
    let typed = "A@B.Example";
    let update = listing(json!([user(&["CAN_SEE_ALL_APPS"])]));
    update.answer(200, user(&[]));
    let create = listing(json!([user(&[])]));
    create.answer(200, json!({"packageName": "com.example"}));
    let patch = listing(json!([granted(&["CAN_ACCESS_APP"])]));
    patch.answer(200, json!({"packageName": "com.example"}));
    let remove = listing(json!([granted(&["CAN_ACCESS_APP"])]));
    remove.empty(204);
    let grant = |home: &Home, verb: &str, extra: &[&str]| {
        let mut args = vec![
            "--yes",
            "--app",
            "com.example",
            "users",
            "grants",
            verb,
            typed,
        ];
        args.extend_from_slice(extra);
        run(home, &args)
    };
    // Act
    let ran = [
        run(
            &update,
            &["users", "update", typed, "--expires", "2027-01-15"],
        ),
        grant(&create, "set", &["--permission", "CAN_ACCESS_APP"]),
        grant(
            &patch,
            "set",
            &[
                "--permission",
                "CAN_ACCESS_APP",
                "--permission",
                "CAN_REPLY_TO_REVIEWS",
            ],
        ),
        grant(&remove, "remove", &[]),
    ];
    // Assert
    for ran in &ran {
        assert_eq!(ran.code, 0, "{}", ran.messages);
    }
    assert_eq!(
        update.calls()[1],
        format!("PATCH {ONE}?updateMask=expirationTime")
    );
    assert_eq!(create.calls()[1], format!("POST {GRANTS}"));
    assert_eq!(
        patch.calls()[1],
        format!("PATCH {GRANT}?updateMask=appLevelPermissions")
    );
    assert_eq!(remove.calls()[1], format!("DELETE {GRANT}"));
}

#[test]
fn users_list_show_and_invite_are_exit_23_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 3] = [
        &["users", "list", "--developer", "123"],
        &["users", "show", "a@b.example", "--developer", "123"],
        &["users", "invite", "a@b.example", "--developer", "123"],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const ACCOUNT: &str = "droidless@example-project.iam.gserviceaccount.com";
const PACKAGE: &str = "com.example.app";

/// The Console's users answer, listing `ACCOUNT` with app permissions for `apps` when given.
fn console_users(apps: Option<&[&str]>) -> Value {
    let mut users = vec![json!({"1": "owner@example.com", "11": 1})];
    if let Some(apps) = apps {
        let apps: Vec<Value> = apps
            .iter()
            .map(|app| json!({"1": {"1": app}, "2": [4]}))
            .collect();
        users.push(json!({"1": ACCOUNT, "3": 1, "6": apps}));
    }
    json!({ "1": users })
}

/// A home whose API credential is `ACCOUNT`'s key, holding a Play Console session whose
/// developer lists the app, and whose users read answers `before`, then `after`.
fn inviting(before: Value, after: Value) -> (Home, droidless_console::ScriptedConsole) {
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer(
        "appSummaries",
        droidless_console::answers::apps(DEV, &[(CONSOLE_APP, PACKAGE)]),
    );
    console.answer("/users", before);
    console.answer("/users", after);
    let home = Home::new(&[])
        .with_env(
            "DROIDLESS_SERVICE_ACCOUNT",
            &droidless_testkit::service_account_json(ACCOUNT),
        )
        .with_console(console.clone());
    (home, console)
}

fn invite_web(home: &Home, extra: &[&str]) -> Ran {
    let mut args = vec![
        "users",
        "invite",
        "--service-account",
        "--app",
        PACKAGE,
        "--developer",
        DEV,
    ];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

#[test]
fn invite_takes_the_email_from_the_credential_when_the_service_account_flag_is_given() {
    // Arrange
    let (home, console) = inviting(console_users(None), console_users(Some(&[CONSOLE_APP])));
    // Act
    let ran = invite_web(&home, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Enter(
                "invite email field",
                ACCOUNT.to_owned()
            )),
        "{:?}",
        console.actions()
    );
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Pick(
                "app option",
                format!(", {PACKAGE}")
            )),
        "{:?}",
        console.actions()
    );
    assert!(home.calls().is_empty(), "{:?}", home.calls());
    assert_eq!(
        ran.out,
        format!("Invited {ACCOUNT} to {PACKAGE} through Play Console.\n")
    );
}

#[test]
fn invite_reads_back_the_permissions_when_the_invite_is_saved() {
    // Arrange
    let (home, console) = inviting(console_users(None), console_users(Some(&[CONSOLE_APP])));
    // Act
    let ran = invite_web(&home, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let actions = console.actions();
    let users = droidless_console::ConsoleAction::Read(format!("v1/developers/{DEV}/users"));
    assert_eq!(
        actions[actions.len() - 3..],
        [
            droidless_console::ConsoleAction::Press("Invite button"),
            droidless_console::ConsoleAction::WaitSaved,
            users,
        ]
    );
    assert_eq!(
        ran.json(),
        json!({
            "developer": DEV,
            "email": ACCOUNT,
            "packageName": PACKAGE,
            "permissions": droidless_console::APP_PERMISSIONS,
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn invite_refuses_with_26_when_the_read_back_lacks_the_app() {
    // Arrange
    let (home, _console) = inviting(console_users(None), console_users(Some(&[])));
    // Act
    let ran = invite_web(&home, &[]);
    // Assert
    assert_eq!(ran.code, 26, "{}", ran.messages);
    assert!(
        ran.messages.contains("the invitation of the API account"),
        "{}",
        ran.messages
    );
}

#[test]
fn invite_sends_nothing_when_the_account_is_already_listed_for_the_app() {
    // Arrange
    let (home, console) = inviting(console_users(Some(&[CONSOLE_APP])), json!({}));
    // Act
    let ran = invite_web(&home, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
    assert_eq!(ran.json()["changed"], json!(false));
}

#[test]
fn invite_opens_no_form_when_dry_run_is_set() {
    // Arrange
    let (home, console) = inviting(console_users(None), json!({}));
    // Act
    let ran = invite_web(&home, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
    assert!(
        ran.out
            .starts_with(&format!("Would invite {ACCOUNT} to {PACKAGE}")),
        "{}",
        ran.out
    );
}

#[test]
fn invite_refuses_with_24_and_the_checklist_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_env(
        "DROIDLESS_SERVICE_ACCOUNT",
        &droidless_testkit::service_account_json(ACCOUNT),
    );
    // Act
    let ran = invite_web(&home, &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages.contains("Invite the API account"),
        "{}",
        ran.messages
    );
}

#[test]
fn invite_is_a_usage_error_when_an_email_comes_with_the_service_account_flag() {
    // Arrange
    let (home, console) = inviting(console_users(None), json!({}));
    // Act
    let ran = invite_web(&home, &["someone@example.com"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

#[test]
fn invite_is_a_usage_error_when_neither_an_email_nor_the_service_account_flag_is_given() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["users", "invite", "--developer", DEV], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
}

#[test]
fn invite_refuses_with_24_when_the_account_is_a_user_without_the_app() {
    // Arrange
    let (home, console) = inviting(console_users(Some(&["3333333333333333333"])), json!({}));
    // Act
    let ran = invite_web(&home, &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("is listed without permissions for {PACKAGE}")),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("Give the API account the app"),
        "{}",
        ran.messages
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn invite_sends_nothing_and_says_so_when_the_account_holds_account_wide_permissions() {
    // Arrange
    let (home, console) = inviting(
        json!({"1": [{"1": ACCOUNT, "3": 1, "5": [1, 2]}]}),
        json!({}),
    );
    // Act
    let ran = invite_web(&home, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "{ACCOUNT} is listed with account-wide permissions, taken to cover {PACKAGE}"
        )),
        "{}",
        ran.messages
    );
    assert_eq!(ran.json()["changed"], json!(false));
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}
