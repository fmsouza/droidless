use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use droidless_http::Response;
use droidless_http::testing::ScriptedTransport;
use droidless_manifest::Parts;
use droidless_play::Play;
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, calls, play_over, script_remote};

const BASE: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";

fn read(play: &Play, parts: &Parts) -> Result<Remote> {
    play.read(PACKAGE, |edit| read_remote(edit, parts, None, 1))
}

#[test]
fn read_remote_lists_images_of_each_type_of_each_locale_when_media_is_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let images: Vec<_> = (0..16)
        .map(|_| json!({"images": [{"id": "1", "sha256": "ab"}]}))
        .collect();
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US", "title": "T"}, {"language": "de-DE"}]}),
        &images,
    );
    // Act
    let remote = read(&play, &Parts::all()).unwrap();
    // Assert
    let kinds = [
        "phoneScreenshots",
        "sevenInchScreenshots",
        "tenInchScreenshots",
        "tvScreenshots",
        "wearScreenshots",
        "icon",
        "featureGraphic",
        "tvBanner",
    ];
    let mut expected = vec![
        format!("GET {BASE}/details"),
        format!("GET {BASE}/listings"),
    ];
    for locale in ["de-DE", "en-US"] {
        expected.extend(
            kinds
                .iter()
                .map(|kind| format!("GET {BASE}/listings/{locale}/{kind}")),
        );
    }
    assert_eq!(calls(&transport), expected);
    assert_eq!(remote.images.len(), 16);
    assert_eq!(
        remote.images[&("de-DE".to_string(), ImageKind::Icon)][0]
            .sha256
            .as_deref(),
        Some("ab")
    );
}

/// How many times a request waits for another to arrive before it gives up.
const SPINS: usize = 10_000_000;

#[test]
fn read_remote_reads_languages_in_parallel_when_given_two_workers() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US"}, {"language": "de-DE"}]}),
        &[],
    );
    let arrived = Arc::new(AtomicUsize::new(0));
    let together = Arc::new(AtomicUsize::new(0));
    let (waiting, met) = (arrived.clone(), together.clone());
    transport.answer_by_path(move |path| {
        let mut parts = path.rsplit('/');
        let kind = parts.next()?;
        let locale = parts.next()?;
        if parts.next()? != "listings" {
            return None;
        }
        // The first request of each language waits for the other language's.
        if kind == "phoneScreenshots" {
            waiting.fetch_add(1, Ordering::SeqCst);
            let mut turns = 0;
            while waiting.load(Ordering::SeqCst) < 2 && turns < SPINS {
                std::thread::yield_now();
                turns += 1;
            }
            if waiting.load(Ordering::SeqCst) >= 2 {
                met.fetch_add(1, Ordering::SeqCst);
            }
        }
        let body = json!({"images": [{"id": format!("{locale}/{kind}"), "sha256": "AB"}]});
        Some(Response {
            status: 200,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.to_string().into_bytes(),
        })
    });
    // Act
    let remote = play
        .read(PACKAGE, |edit| read_remote(edit, &Parts::all(), None, 2))
        .unwrap();
    // Assert
    assert_eq!(together.load(Ordering::SeqCst), 2);
    assert_eq!(remote.images.len(), 16);
    for locale in ["de-DE", "en-US"] {
        let icon = &remote.images[&(locale.to_string(), ImageKind::Icon)];
        assert_eq!(
            icon[0].id.as_deref(),
            Some(format!("{locale}/icon").as_str())
        );
        assert_eq!(icon[0].sha256.as_deref(), Some("ab"));
    }
}

#[test]
fn read_remote_reads_only_the_asked_languages_when_some_are_given() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let images: Vec<_> = (0..8).map(|_| json!({"images": []})).collect();
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US"}, {"language": "fr-FR"}]}),
        &images,
    );
    let asked: BTreeSet<String> = ["en-US".to_string(), "xx-XX".to_string()].into();
    // Act
    let remote = play
        .read(PACKAGE, |edit| {
            read_remote(edit, &Parts::all(), Some(&asked), 1)
        })
        .unwrap();
    // Assert
    let reads = calls(&transport);
    assert_eq!(reads.len(), 10);
    assert!(
        reads.iter().all(|call| !call.contains("fr-FR")),
        "{reads:?}"
    );
    assert_eq!(remote.images.len(), 8);
    assert!(remote.listings.contains_key("fr-FR"));
}

#[test]
fn read_remote_reads_the_default_languages_images_when_it_is_not_among_the_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let images: Vec<_> = (0..16).map(|_| json!({"images": []})).collect();
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US"}, {"language": "fr-FR"}, {"language": "de-DE"}]}),
        &images,
    );
    let asked: BTreeSet<String> = ["fr-FR".to_string()].into();
    // Act
    let remote = play
        .read(PACKAGE, |edit| {
            read_remote(edit, &Parts::all(), Some(&asked), 1)
        })
        .unwrap();
    // Assert
    let reads = calls(&transport);
    assert_eq!(reads.len(), 18);
    assert!(
        reads
            .iter()
            .any(|call| call.contains("/listings/en-US/icon"))
    );
    assert!(
        reads.iter().all(|call| !call.contains("de-DE")),
        "{reads:?}"
    );
    assert_eq!(remote.images.len(), 16);
}

#[test]
fn read_remote_reads_no_images_when_only_text_is_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US", "contactEmail": "a@b.example"}),
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &[],
    );
    let parts = Parts::only(&["text".to_string()]).unwrap();
    // Act
    let remote = read(&play, &parts).unwrap();
    // Assert
    assert_eq!(
        calls(&transport),
        [
            format!("GET {BASE}/details"),
            format!("GET {BASE}/listings")
        ]
    );
    assert_eq!(remote.details.contact_email.as_deref(), Some("a@b.example"));
    assert_eq!(remote.listings["en-US"].title.as_deref(), Some("T"));
    assert!(remote.images.is_empty());
}

#[test]
fn read_remote_is_an_account_error_when_a_listing_has_no_language() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_remote(
        &transport,
        json!({}),
        json!({"listings": [{"title": "T"}]}),
        &[],
    );
    let parts = Parts::only(&["text".to_string()]).unwrap();
    // Act
    let error = read(&play, &parts).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.cause(), "Play listed a listing without a language");
    assert_eq!(error.fix(), Some("run droidless live-check, and report it"));
}

#[test]
fn read_remote_lowercases_plays_image_hash_when_it_comes_in_capitals() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut images = vec![json!({"images": [{"id": "1", "sha256": "ABCDEF0123"}]})];
    images.extend((0..7).map(|_| json!({})));
    script_remote(
        &transport,
        json!({"defaultLanguage": "en-US"}),
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &images,
    );
    // Act
    let remote = read(&play, &Parts::all()).unwrap();
    // Assert
    let phone = &remote.images[&("en-US".to_string(), ImageKind::PhoneScreenshots)];
    assert_eq!(phone[0].sha256.as_deref(), Some("abcdef0123"));
}

fn read_language(language: &str) -> Error {
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_remote(
        &transport,
        json!({}),
        json!({"listings": [{"language": language, "title": "T"}]}),
        &[],
    );
    let parts = Parts::only(&["text".to_string()]).unwrap();
    read(&play, &parts).unwrap_err()
}

#[test]
fn read_remote_is_an_account_error_when_a_language_is_not_a_safe_folder_name() {
    // Arrange
    let languages = ["../evil", "en/US", "en\\US", "..", ""];
    // Act
    let errors: Vec<Error> = languages
        .iter()
        .map(|language| read_language(language))
        .collect();
    // Assert
    for (language, error) in languages.iter().zip(&errors) {
        assert_eq!(error.exit_code(), 20, "{language:?}");
        assert_eq!(
            error.cause(),
            format!(
                "Play listed the language {language:?}, which droidless cannot name a directory after"
            )
        );
        assert_eq!(error.fix(), Some("run droidless live-check, and report it"));
    }
}
