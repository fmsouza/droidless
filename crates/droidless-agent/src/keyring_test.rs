use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Clock, Env, Secret, Stage};
use droidless_testkit::FakeClock;
use droidless_vault::{Hold, KeyCache, Place};
use linux_keyutils::{KeyRing, KeyRingIdentifier};

use super::*;

const HOUR: Duration = Duration::from_secs(3_600);

/// The calling thread's own keyring, emptied when the test ends. A test never touches the session
/// keyring, where a real unlock may be held, and every test runs on a thread of its own.
struct Private(KeyRing);

impl Drop for Private {
    fn drop(&mut self) {
        let _ = self.0.clear();
    }
}

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ))
}

/// A keyring for the tests on a keyring of its own, or `None` where the kernel refuses one. On CI
/// a refusal fails the test.
fn keyring(clock: &Arc<FakeClock>) -> Option<(KernelKeyring, Private)> {
    let session = KernelKeyring::new(Arc::clone(clock) as Arc<dyn Clock>);
    if Env::from_process().get("CI").is_some() {
        assert!(session.works(), "CI must have a working kernel keyring");
    }
    if !session.works() {
        return None;
    }
    let ring = KeyRing::from_special_id(KeyRingIdentifier::Thread, true).ok()?;
    let keyring = KernelKeyring::in_keyring(Arc::clone(clock) as Arc<dyn Clock>, ring);
    Some((keyring, Private(ring)))
}

fn hold(clock: &FakeClock, duration: Duration, idle: Option<Duration>) -> Hold {
    Hold {
        duration,
        idle,
        typed_at: clock.now(),
    }
}

#[test]
fn put_then_get_returns_the_key_when_the_keyring_works() {
    // Arrange
    let clock = clock();
    let Some((keyring, _private)) = keyring(&clock) else {
        return;
    };
    let key = Secret::new(b"the data key".to_vec());

    // Act
    let held = keyring.put("store-get", &key, hold(&clock, HOUR, None));
    let got = keyring.get("store-get");
    let _ = keyring.forget();

    // Assert
    assert_eq!(held.unwrap().place, Place::KernelKeyring);
    assert_eq!(got.unwrap().unwrap().expose(), b"the data key");
}

#[test]
fn put_caps_the_time_at_one_hour_when_more_is_asked() {
    // Arrange
    let clock = clock();
    let Some((keyring, _private)) = keyring(&clock) else {
        return;
    };
    let now = 1_700_000_000;
    let key = Secret::new(b"k".to_vec());

    // Act
    let put = keyring.put("store-cap", &key, hold(&clock, 8 * HOUR, None));
    let held = keyring.held();
    let _ = keyring.forget();

    // Assert
    assert_eq!(put.unwrap().until, now + 3_600);
    let held = held.unwrap();
    let own = held
        .iter()
        .find(|held| held.store_id == "store-cap")
        .unwrap();
    assert_eq!(own.until, now + 3_600);
}

#[test]
fn put_is_a_usage_error_when_an_idle_time_is_asked() {
    // Arrange
    let clock = clock();
    let Some((keyring, _private)) = keyring(&clock) else {
        return;
    };
    let key = Secret::new(b"k".to_vec());

    // Act
    let error = keyring
        .put("store-idle", &key, hold(&clock, HOUR, Some(HOUR / 2)))
        .unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert_eq!(error.stage().exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] the kernel keyring cannot end an unlock after idle time — leave out --idle"
    );
}

#[test]
fn forget_revokes_the_key_when_one_is_held() {
    // Arrange
    let clock = clock();
    let Some((keyring, _private)) = keyring(&clock) else {
        return;
    };
    let key = Secret::new(b"k".to_vec());
    keyring
        .put("store-forget", &key, hold(&clock, HOUR, None))
        .unwrap();

    // Act
    let forgotten = keyring.forget().unwrap();
    let got = keyring.get("store-forget").unwrap();
    let held = keyring.held().unwrap();

    // Assert
    assert!(forgotten >= 1);
    assert!(got.is_none());
    assert!(held.iter().all(|held| held.store_id != "store-forget"));
}

#[test]
fn put_restricts_the_key_to_its_possessor_when_it_stores_the_real_key() {
    // Arrange
    let clock = clock();
    let Some((keyring, private)) = keyring(&clock) else {
        return;
    };
    let key = Secret::new(b"the data key".to_vec());

    // Act
    keyring
        .put("store-perms", &key, hold(&clock, HOUR, None))
        .unwrap();
    let links = private.0.get_links(16).unwrap();
    let stored = links
        .iter()
        .filter_map(|link| link.as_key())
        .next()
        .unwrap();
    let permissions = stored.metadata().unwrap().get_perms().bits();
    let payload = stored.read_to_vec().unwrap();

    // Assert
    assert_eq!(permissions, 0x3f00_0000);
    assert_eq!(payload, b"the data key");
}

#[test]
fn put_caps_the_time_at_one_hour_from_now_when_the_key_was_typed_in_the_future() {
    // Arrange
    let clock = clock();
    let Some((keyring, _private)) = keyring(&clock) else {
        return;
    };
    let key = Secret::new(b"k".to_vec());
    let typed_at = clock.now() + 2 * HOUR;
    let ahead = Hold {
        duration: HOUR,
        idle: None,
        typed_at,
    };

    // Act
    let held = keyring.put("store-future", &key, ahead).unwrap();

    // Assert
    assert_eq!(held.until, 1_700_000_000 + 3_600);
}

#[test]
fn get_returns_the_newest_key_when_two_are_held_for_one_store() {
    // Arrange
    let clock = clock();
    let Some((keyring, private)) = keyring(&clock) else {
        return;
    };
    private
        .0
        .add_key("droidless:store-two:100", b"old")
        .unwrap();
    private
        .0
        .add_key("droidless:store-two:200", b"new")
        .unwrap();
    private
        .0
        .add_key("droidless:store-two:later", b"bad")
        .unwrap();

    // Act
    let got = keyring.get("store-two").unwrap().unwrap();

    // Assert
    assert_eq!(got.expose(), b"new");
}
