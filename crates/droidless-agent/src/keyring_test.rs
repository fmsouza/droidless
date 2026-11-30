use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Clock, Env, Secret, Stage};
use droidless_testkit::FakeClock;
use droidless_vault::{Hold, KeyCache, Place};

use super::*;

const HOUR: Duration = Duration::from_secs(3_600);

/// Every test shares the session keyring, and `forget` empties it: one test at a time.
static KEYRING: Mutex<()> = Mutex::new(());

fn exclusive() -> MutexGuard<'static, ()> {
    KEYRING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ))
}

/// A keyring for the tests, or `None` where the kernel refuses it. On CI a refusal fails the test.
fn keyring(clock: &Arc<FakeClock>) -> Option<KernelKeyring> {
    let keyring = KernelKeyring::new(Arc::clone(clock) as Arc<dyn Clock>);
    if Env::from_process().get("CI").is_some() {
        assert!(keyring.works(), "CI must have a working kernel keyring");
    }
    keyring.works().then_some(keyring)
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
    let _one = exclusive();
    let clock = clock();
    let Some(keyring) = keyring(&clock) else {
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
    let _one = exclusive();
    let clock = clock();
    let Some(keyring) = keyring(&clock) else {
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
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].store_id, "store-cap");
    assert_eq!(held[0].until, now + 3_600);
}

#[test]
fn put_is_a_usage_error_when_an_idle_time_is_asked() {
    // Arrange
    let _one = exclusive();
    let clock = clock();
    let Some(keyring) = keyring(&clock) else {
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
    let _one = exclusive();
    let clock = clock();
    let Some(keyring) = keyring(&clock) else {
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
    assert_eq!(forgotten, 1);
    assert!(got.is_none());
    assert!(held.is_empty());
}
