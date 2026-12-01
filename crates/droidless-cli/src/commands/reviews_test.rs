use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const REVIEWS: &str = "/androidpublisher/v3/applications/com.example.app/reviews";
const ONE: &str = "/androidpublisher/v3/applications/com.example.app/reviews/r1";
const REPLY: &str = "/androidpublisher/v3/applications/com.example.app/reviews/r1:reply";

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

/// A review of `stars` stars with `text`, answered by the developer when `reply` is given.
fn review(id: &str, stars: i32, text: &str, reply: bool) -> Value {
    let mut comments = vec![json!({"userComment": {"starRating": stars, "text": text}})];
    if reply {
        comments.push(json!({"developerComment": {
            "text": "Thanks",
            "lastModified": {"seconds": "1700000000"},
        }}));
    }
    json!({"reviewId": id, "authorName": "A", "comments": comments})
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

/// A home whose `reviews.get` answers `review` and then `reviews.reply` answers a result.
fn replying(review: Value) -> Home {
    let home = Home::new(&[]).with_play();
    home.answer(200, review);
    home.answer(
        200,
        json!({"result": {"replyText": "Thanks", "lastEdited": {"seconds": "1700000500"}}}),
    );
    home
}

#[test]
fn reviews_list_follows_token_pagination_when_there_are_two_pages() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({
            "reviews": [review("r1", 5, "Great", false)],
            "tokenPagination": {"nextPageToken": "t2"},
        }),
    );
    home.answer(200, json!({"reviews": [review("r2", 1, "Bad", false)]}));
    // Act
    let ran = run(&home, &["reviews", "list", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "reviews": [review("r1", 5, "Great", false), review("r2", 1, "Bad", false)],
        })
    );
    assert_eq!(
        home.calls(),
        [format!("GET {REVIEWS}"), format!("GET {REVIEWS}?token=t2")]
    );
}

#[test]
fn reviews_list_prints_one_line_per_review_when_the_text_is_long_or_has_controls() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let long = format!("{}\u{1b}[31m{}", "é".repeat(59), "z".repeat(40));
    home.answer(
        200,
        json!({"reviews": [review("r1", 4, &long, false), review("r2", 2, "two\nlines\there", false)]}),
    );
    // Act
    let ran = run(&home, &["reviews", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let lines: Vec<&str> = ran.out.lines().collect();
    assert_eq!(
        lines,
        [
            format!("r1  4★  {}\u{fffd}", "é".repeat(59)),
            "r2  2★  two lines here".to_owned(),
        ]
    );
}

#[test]
fn reviews_show_passes_the_translation_language_when_given_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, review("r1", 3, "Gut", false));
    // Act
    let ran = run(
        &home,
        &["reviews", "show", "r1", "--translate", "en_US", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {ONE}?translationLanguage=en_US")]
    );
    assert_eq!(ran.json(), review("r1", 3, "Gut", false));
}

#[test]
fn reviews_show_is_a_usage_error_and_sends_nothing_when_the_id_would_move_the_path() {
    // Arrange
    let ids = ["../x", "a/b", ".."];
    let homes: Vec<Home> = ids.iter().map(|_| Home::new(&[]).with_play()).collect();
    // Act
    let ran: Vec<Ran> = ids
        .iter()
        .zip(&homes)
        .map(|(id, home)| run(home, &["reviews", "show", id]))
        .collect();
    // Assert
    for ((id, home), ran) in ids.iter().zip(&homes).zip(&ran) {
        assert_eq!(ran.code, 64, "{id}: {}", ran.messages);
        assert!(home.transport.sent().is_empty(), "{id}");
    }
}

#[test]
fn reviews_reply_sends_the_text_when_the_review_has_no_reply() {
    // Arrange
    let home = replying(review("r1", 5, "Great", false));
    // Act
    let ran = run(
        &home,
        &["reviews", "reply", "r1", "--text", "  Thanks\n", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {ONE}"), format!("POST {REPLY}")]
    );
    assert_eq!(
        bodies(&home, Method::Post).last().unwrap(),
        &json!({"replyText": "Thanks"})
    );
    assert_eq!(
        ran.json(),
        json!({
            "reviewId": "r1",
            "replyText": "Thanks",
            "replaces": false,
            "changed": true,
            "dryRun": false,
            "result": {"replyText": "Thanks", "lastEdited": {"seconds": "1700000500"}},
        })
    );
}

#[test]
fn reviews_reply_reads_the_trimmed_text_from_the_file_when_given_one() {
    // Arrange
    let home = replying(review("r1", 5, "Great", false));
    let file = home.file("reply.txt", "\n  Thanks a lot\n");
    // Act
    let ran = run(
        &home,
        &["reviews", "reply", "r1", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        bodies(&home, Method::Post).last().unwrap(),
        &json!({"replyText": "Thanks a lot"})
    );
}

#[test]
fn reviews_reply_is_exit_10_and_sends_nothing_when_the_file_is_missing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("reply.txt", "x");
    let missing = file.with_file_name("missing.txt");
    // Act
    let ran = run(
        &home,
        &[
            "reviews",
            "reply",
            "r1",
            "--file",
            missing.to_str().unwrap(),
        ],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reviews_reply_asks_then_sends_when_it_would_replace_a_reply_and_the_user_agrees() {
    // Arrange
    let home = replying(review("r1", 5, "Great", true));
    // Act
    let ran = home.run(
        &[
            "--yes", "--app", APP, "reviews", "reply", "r1", "--text", "New",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls().len(), 2);
    assert_eq!(
        bodies(&home, Method::Post).last().unwrap(),
        &json!({"replyText": "New"})
    );
}

#[test]
fn reviews_reply_is_exit_23_when_it_would_replace_a_reply_under_no_input() {
    // Arrange
    let home = replying(review("r1", 5, "Great", true));
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--app",
            APP,
            "reviews",
            "reply",
            "r1",
            "--text",
            "New",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Replace your reply of 2023-11-14T22:13:20Z?"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("GET {ONE}")]);
}

#[test]
fn reviews_reply_sends_nothing_when_the_user_declines_to_replace() {
    // Arrange
    let home = replying(review("r1", 5, "Great", true));
    // Act
    let ran = home.run_typing(
        &[
            "--app", APP, "reviews", "reply", "r1", "--text", "New", "--json",
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {ONE}")]);
    assert_eq!(
        ran.json(),
        json!({
            "reviewId": "r1",
            "replyText": "New",
            "replaces": true,
            "changed": false,
            "dryRun": false,
            "result": null,
        })
    );
}

#[test]
fn reviews_reply_is_a_usage_error_when_the_text_is_longer_than_350_characters() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let text = "x".repeat(351);
    // Act
    let ran = run(&home, &["reviews", "reply", "r1", "--text", &text]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.contains("351 characters"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reviews_reply_counts_characters_not_bytes_when_the_text_is_accented() {
    // Arrange
    let home = replying(review("r1", 5, "Great", false));
    let text = "é".repeat(350);
    // Act
    let ran = run(&home, &["reviews", "reply", "r1", "--text", &text]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        bodies(&home, Method::Post).last().unwrap(),
        &json!({"replyText": text})
    );
}

#[test]
fn reviews_reply_is_a_usage_error_when_there_is_no_text_or_it_is_blank() {
    // Arrange
    let cases = [
        vec!["reviews", "reply", "r1"],
        vec!["reviews", "reply", "r1", "--text", " \n "],
    ];
    let homes: Vec<Home> = cases.iter().map(|_| Home::new(&[]).with_play()).collect();
    // Act
    let ran: Vec<Ran> = cases
        .iter()
        .zip(&homes)
        .map(|(args, home)| run(home, args))
        .collect();
    // Assert
    for ((args, home), ran) in cases.iter().zip(&homes).zip(&ran) {
        assert_eq!(ran.code, 64, "{args:?}: {}", ran.messages);
        assert!(home.transport.sent().is_empty());
    }
}

#[test]
fn reviews_reply_sends_nothing_when_dry_run() {
    // Arrange
    let home = replying(review("r1", 5, "Great", true));
    // Act
    let ran = run(
        &home,
        &[
            "reviews",
            "reply",
            "r1",
            "--text",
            "New",
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {ONE}")]);
    assert_eq!(
        ran.json(),
        json!({
            "reviewId": "r1",
            "replyText": "New",
            "replaces": true,
            "changed": false,
            "dryRun": true,
            "result": null,
        })
    );
}

#[test]
fn reviews_reply_is_a_usage_error_and_sends_nothing_when_the_file_is_not_utf8() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("reply.txt", "");
    std::fs::write(&file, b"Thanks \xff\xfe a lot").unwrap();
    let shown = file.to_str().unwrap();
    // Act
    let ran = run(&home, &["reviews", "reply", "r1", "--file", shown]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        format!(
            "[usage] {} is not UTF-8 text — save it as UTF-8",
            droidless_core::quoted(shown, 60)
        )
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn reviews_list_and_show_are_exit_23_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 2] = [
        &["reviews", "list", "--app", APP],
        &["reviews", "show", "r1", "--app", APP],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
