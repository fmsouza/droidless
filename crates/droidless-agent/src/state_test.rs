use std::time::UNIX_EPOCH;

use super::*;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

fn t0() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// Wall time `secs` after `T0`.
fn at(secs: u64) -> SystemTime {
    t0() + Duration::from_secs(secs)
}

/// Awake time `secs` after `T0`: wall and awake time move together, so no sleep is seen.
fn awake(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn settings() -> AgentSettings {
    AgentSettings {
        maximum: Duration::from_secs(7 * DAY),
        lock_on_sleep: false,
        lock_on_screen_lock: false,
        lease: false,
    }
}

fn state(settings: AgentSettings) -> AgentState {
    AgentState::new(settings, t0(), Duration::ZERO)
}

fn terminal(leader: u64) -> GrantKey {
    GrantKey { leader, started: 1 }
}

fn key(text: &str) -> Secret {
    Secret::new(text.as_bytes().to_vec())
}

fn hold(duration_secs: u64) -> Hold {
    Hold {
        duration: Duration::from_secs(duration_secs),
        idle: Some(Duration::from_secs(2 * HOUR)),
        typed_at: t0(),
    }
}

fn epoch(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn get_is_refused_when_the_caller_is_another_terminal() {
    // Arrange
    let mut state = state(settings());
    state
        .put(
            GrantKey {
                leader: 10,
                started: 1,
            },
            "s",
            key("k"),
            hold(8 * HOUR),
            t0(),
        )
        .unwrap();

    // Act
    let granted = state.get(
        GrantKey {
            leader: 10,
            started: 1,
        },
        "s",
        at(1),
    );
    let other_leader = state.get(
        GrantKey {
            leader: 11,
            started: 1,
        },
        "s",
        at(1),
    );
    let other_start = state.get(
        GrantKey {
            leader: 10,
            started: 2,
        },
        "s",
        at(1),
    );

    // Assert
    assert_eq!(granted.unwrap().expose(), b"k");
    assert_eq!(other_leader.unwrap_err(), Refusal::NotGranted);
    assert_eq!(other_start.unwrap_err(), Refusal::NotGranted);
}

#[test]
fn get_is_refused_when_the_caller_was_granted_only_another_store() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), hold(HOUR), t0())
        .unwrap();
    state
        .put(terminal(2), "s", key("k"), hold(HOUR), t0())
        .unwrap();

    // Act
    let other_store = state.get(terminal(1), "other", at(1));

    // Assert
    assert_eq!(other_store.unwrap_err(), Refusal::NotGranted);
}

#[test]
fn tick_drops_the_key_when_its_time_is_over() {
    // Arrange
    let mut state = state(settings());
    state
        .put(
            terminal(1),
            "s",
            key("k"),
            Hold {
                idle: None,
                ..hold(8 * HOUR)
            },
            t0(),
        )
        .unwrap();

    // Act
    let early = state.tick(at(8 * HOUR - 1), awake(8 * HOUR - 1), None);
    let late = state.tick(at(8 * HOUR + 1), awake(8 * HOUR + 1), None);
    let got = state.get(terminal(1), "s", at(8 * HOUR + 1));

    // Assert
    assert_eq!(early, Tick::Keep);
    assert_eq!(late, Tick::Exit);
    assert_eq!(got.unwrap_err(), Refusal::NotHeld);
}

#[test]
fn get_is_refused_when_the_key_is_past_its_end_and_no_tick_came() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), hold(HOUR), t0())
        .unwrap();

    // Act
    let got = state.get(terminal(1), "s", at(HOUR + 1));

    // Assert
    assert_eq!(got.unwrap_err(), Refusal::NotHeld);
    assert!(state.held(terminal(1)).is_empty());
}

#[test]
fn tick_drops_the_key_when_it_was_idle_for_two_hours() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();
    state.get(terminal(1), "s", at(HOUR)).unwrap();

    // Act
    let kept = state.tick(at(2 * HOUR + 59 * 60), awake(2 * HOUR + 59 * 60), None);
    let dropped = state.tick(at(3 * HOUR + 1), awake(3 * HOUR + 1), None);

    // Assert
    assert_eq!(kept, Tick::Keep);
    assert_eq!(dropped, Tick::Exit);
    assert!(state.held(terminal(1)).is_empty());
}

#[test]
fn tick_keeps_an_idle_key_when_it_is_a_lease() {
    // Arrange
    let mut state = state(AgentSettings {
        lease: true,
        ..settings()
    });
    let held = state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();

    // Act
    let tick = state.tick(at(5 * HOUR), awake(5 * HOUR), None);
    let got = state.get(terminal(1), "s", at(5 * HOUR));

    // Assert
    assert_eq!(held.idle_until, None);
    assert!(held.lease);
    assert_eq!(tick, Tick::Keep);
    assert_eq!(got.unwrap().expose(), b"k");
}

#[test]
fn tick_drops_everything_when_the_machine_slept() {
    // Arrange
    let mut sleeper = state(AgentSettings {
        lock_on_sleep: true,
        ..settings()
    });
    let mut ignorer = state(settings());
    for state in [&mut sleeper, &mut ignorer] {
        state
            .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
            .unwrap();
    }

    // Act
    let slept = sleeper.tick(at(600), awake(5), None);
    let ignored = ignorer.tick(at(600), awake(5), None);

    // Assert
    assert_eq!(slept, Tick::Exit);
    assert!(sleeper.held(terminal(1)).is_empty());
    assert_eq!(ignored, Tick::Keep);
    assert_eq!(ignorer.held(terminal(1)).len(), 1);
}

#[test]
fn tick_keeps_the_key_when_the_clock_drifts_less_than_thirty_seconds() {
    // Arrange
    let mut state = state(AgentSettings {
        lock_on_sleep: true,
        ..settings()
    });
    state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();

    // Act
    let tick = state.tick(at(100), awake(100 - 29), None);

    // Assert
    assert_eq!(tick, Tick::Keep);
}

#[test]
fn tick_drops_everything_when_the_screen_is_locked() {
    // Arrange
    let mut state = state(AgentSettings {
        lock_on_screen_lock: true,
        ..settings()
    });
    state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();

    // Act
    let unknown = state.tick(at(10), awake(10), None);
    let unlocked = state.tick(at(20), awake(20), Some(false));
    let locked = state.tick(at(30), awake(30), Some(true));

    // Assert
    assert_eq!(unknown, Tick::Keep);
    assert_eq!(unlocked, Tick::Keep);
    assert_eq!(locked, Tick::Exit);
    assert!(state.held(terminal(1)).is_empty());
}

#[test]
fn tick_keeps_the_key_when_the_screen_is_locked_and_the_setting_is_off() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();

    // Act
    let tick = state.tick(at(10), awake(10), Some(true));

    // Assert
    assert_eq!(tick, Tick::Keep);
}

#[test]
fn tick_keeps_a_new_agent_until_its_first_key_when_nothing_is_held() {
    // Arrange
    let mut waiting = state(settings());
    let mut used = state(settings());
    used.put(terminal(1), "s", key("k"), hold(HOUR), t0())
        .unwrap();
    used.lock();

    // Act
    let at_59 = waiting.tick(at(59), awake(59), None);
    let at_61 = waiting.tick(at(61), awake(61), None);
    let after_use = used.tick(at(1), awake(1), None);

    // Assert
    assert_eq!(at_59, Tick::Keep);
    assert_eq!(at_61, Tick::Exit);
    assert_eq!(after_use, Tick::Exit);
}

#[test]
fn put_is_refused_when_it_asks_for_more_than_the_maximum() {
    // Arrange
    let mut state = state(settings());

    // Act
    let refused = state.put(terminal(1), "s", key("k"), hold(8 * DAY), t0());
    let allowed = state.put(terminal(1), "s", key("k"), hold(7 * DAY), t0());

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::TooLong);
    assert!(allowed.is_ok());
}

#[test]
fn put_is_refused_when_the_key_is_over_128_kib() {
    // Arrange
    let mut state = state(settings());
    let big = Secret::new(vec![0; 128 * 1024 + 1]);
    let fits = Secret::new(vec![0; 128 * 1024]);

    // Act
    let refused = state.put(terminal(1), "s", big, hold(HOUR), t0());
    let allowed = state.put(terminal(1), "s", fits, hold(HOUR), t0());

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::TooLarge);
    assert!(allowed.is_ok());
}

#[test]
fn put_ends_at_the_hold_when_it_is_shorter_than_the_maximum() {
    // Arrange
    let mut state = state(settings());

    // Act
    let held = state
        .put(terminal(1), "s", key("k"), hold(8 * HOUR), t0())
        .unwrap();

    // Assert
    assert_eq!(held.store_id, "s");
    assert_eq!(held.until, epoch(at(8 * HOUR)));
    assert_eq!(held.idle_until, Some(epoch(at(2 * HOUR))));
    assert!(!held.lease);
}

#[test]
fn put_never_extends_past_seven_days_from_when_the_passphrase_was_typed() {
    // Arrange
    let no_idle = |duration_secs, typed_at| Hold {
        idle: None,
        typed_at,
        ..hold(duration_secs)
    };
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), no_idle(7 * DAY, t0()), t0())
        .unwrap();

    // Act
    // A later put carries its own typed_at, which the earlier one outranks.
    let held = state
        .put(
            terminal(1),
            "s",
            key("k"),
            no_idle(2 * DAY, at(6 * DAY)),
            at(6 * DAY),
        )
        .unwrap();

    // Assert
    assert_eq!(held.until, epoch(at(7 * DAY)));
}

#[test]
fn put_is_refused_when_the_store_is_held_under_another_key() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("one"), hold(HOUR), t0())
        .unwrap();

    // Act
    let refused = state.put(terminal(2), "s", key("two"), hold(HOUR), at(1));
    let owner = state.get(terminal(1), "s", at(2));
    let intruder = state.get(terminal(2), "s", at(2));

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::NotGranted);
    assert_eq!(owner.unwrap().expose(), b"one");
    assert_eq!(intruder.unwrap_err(), Refusal::NotGranted);
}

#[test]
fn put_leaves_old_grants_out_when_the_store_is_held_anew() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("old"), hold(HOUR), t0())
        .unwrap();
    state.tick(at(HOUR + 1), awake(HOUR + 1), None);

    // Act
    state
        .put(terminal(2), "s", key("new"), hold(HOUR), at(HOUR + 2))
        .unwrap();
    let old_terminal = state.get(terminal(1), "s", at(HOUR + 3));

    // Assert
    assert_eq!(old_terminal.unwrap_err(), Refusal::NotGranted);
}

#[test]
fn put_grants_another_terminal_only_when_it_knows_the_key() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("secret"), hold(HOUR), t0())
        .unwrap();

    // Act
    let wrong = state.put(terminal(2), "s", key("secreT"), hold(HOUR), t0());
    let shorter = state.put(terminal(2), "s", key("secre"), hold(HOUR), t0());
    let longer = state.put(terminal(2), "s", key("secret!"), hold(HOUR), t0());
    let before = state.get(terminal(2), "s", at(1));
    let right = state.put(terminal(2), "s", key("secret"), hold(HOUR), t0());
    let after = state.get(terminal(2), "s", at(2));

    // Assert
    assert_eq!(wrong.unwrap_err(), Refusal::NotGranted);
    assert_eq!(shorter.unwrap_err(), Refusal::NotGranted);
    assert_eq!(longer.unwrap_err(), Refusal::NotGranted);
    assert_eq!(before.unwrap_err(), Refusal::NotGranted);
    assert!(right.is_ok());
    assert_eq!(after.unwrap().expose(), b"secret");
}

#[test]
fn put_is_full_when_a_ninth_store_is_added() {
    // Arrange
    let mut state = state(settings());
    for n in 0..8 {
        state
            .put(terminal(1), &format!("s{n}"), key("k"), hold(HOUR), t0())
            .unwrap();
    }

    // Act
    let ninth = state.put(terminal(1), "s8", key("k"), hold(HOUR), t0());
    let again = state.put(terminal(1), "s0", key("k"), hold(HOUR), t0());

    // Assert
    assert_eq!(ninth.unwrap_err(), Refusal::Full);
    assert!(again.is_ok());
    assert_eq!(state.held(terminal(1)).len(), 8);
}

#[test]
fn put_is_full_when_the_grants_are_all_taken() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(0), "s", key("k"), hold(HOUR), t0())
        .unwrap();
    for n in 1..64 {
        state
            .put(terminal(n), "s", key("k"), hold(HOUR), t0())
            .unwrap();
    }

    // Act
    let refused = state.put(terminal(64), "s", key("k"), hold(HOUR), t0());
    let again = state.put(terminal(5), "s", key("k"), hold(HOUR), t0());

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::Full);
    assert!(again.is_ok());
}

#[test]
fn lock_forgets_everything_when_a_lock_arrives() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "a", key("k"), hold(HOUR), t0())
        .unwrap();
    state
        .put(terminal(1), "b", key("k"), hold(HOUR), t0())
        .unwrap();

    // Act
    let dropped = state.lock();
    let got = state.get(terminal(1), "a", at(1));
    let again = state.lock();

    // Assert
    assert_eq!(dropped, 2);
    assert!(state.held(terminal(1)).is_empty());
    assert_eq!(got.unwrap_err(), Refusal::NotGranted);
    assert_eq!(again, 0);
}

#[test]
fn put_is_refused_when_the_idle_time_overflows_the_clock() {
    // Arrange
    let mut state = state(settings());
    let huge_idle = Hold {
        idle: Some(Duration::from_secs(u64::MAX)),
        ..hold(HOUR)
    };

    // Act
    let refused = state.put(terminal(1), "s", key("k"), huge_idle, t0());

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::TooLong);
    assert!(state.held(terminal(1)).is_empty());
}

#[test]
fn put_is_refused_when_the_hold_overflows_the_clock() {
    // Arrange
    let mut state = state(AgentSettings {
        maximum: Duration::MAX,
        ..settings()
    });
    let huge = Hold {
        duration: Duration::from_secs(u64::MAX),
        ..hold(HOUR)
    };

    // Act
    let refused = state.put(terminal(1), "s", key("k"), huge, t0());

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::TooLong);
}

#[test]
fn put_is_refused_when_its_end_is_not_after_now() {
    // Arrange
    let mut state = state(settings());

    // Act
    let empty_hold = state.put(terminal(1), "a", key("k"), hold(0), t0());
    let typed_long_ago = state.put(terminal(1), "b", key("k"), hold(HOUR), at(7 * DAY));

    // Assert
    assert_eq!(empty_hold.unwrap_err(), Refusal::TooLong);
    assert_eq!(typed_long_ago.unwrap_err(), Refusal::TooLong);
    assert!(state.held(terminal(1)).is_empty());
}

#[test]
fn held_marks_only_the_callers_grants_when_two_terminals_ask() {
    // Arrange
    let mut state = state(settings());
    state
        .put(terminal(1), "s", key("k"), hold(HOUR), t0())
        .unwrap();

    // Act
    let for_a = state.held(terminal(1));
    let for_b = state.held(terminal(2));

    // Assert
    assert!(for_a[0].granted);
    assert!(!for_b[0].granted);
}

#[test]
fn put_leaves_no_grant_when_it_is_refused_as_too_long() {
    // Arrange
    let mut state = state(settings());
    let past = Hold {
        typed_at: t0() - Duration::from_secs(8 * DAY),
        ..hold(HOUR)
    };

    // Act
    let refused = state.put(terminal(1_000), "late", key("k"), past, t0());
    let others: Vec<_> = (0..64)
        .map(|n| state.put(terminal(n), "s", key("k"), hold(HOUR), t0()))
        .collect();

    // Assert
    assert_eq!(refused.unwrap_err(), Refusal::TooLong);
    assert!(others.iter().all(Result::is_ok));
}

#[test]
fn prune_drops_the_grants_of_terminals_that_are_gone_when_they_have_exited() {
    // Arrange
    let mut state = state(settings());
    for leader in [1, 2] {
        state
            .put(terminal(leader), "s", key("k"), hold(HOUR), t0())
            .unwrap();
    }

    // Act
    state.prune(&|grant| grant == terminal(1));
    let gone = state.get(terminal(2), "s", at(1));
    let alive = state.get(terminal(1), "s", at(1));

    // Assert
    assert_eq!(gone.unwrap_err(), Refusal::NotGranted);
    assert_eq!(alive.unwrap().expose(), b"k");
}
