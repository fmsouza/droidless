use std::sync::atomic::{AtomicUsize, Ordering};

use droidless_core::{Error, Stage};

use super::*;

const SPINS: usize = 10_000_000;

#[test]
fn each_group_returns_results_in_group_order_when_workers_finish_out_of_order() {
    // Arrange
    let started = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let work = |group: usize| -> Result<usize> {
        started.fetch_add(1, Ordering::SeqCst);
        if group == 0 {
            // The first group finishes last: it waits for the other two.
            let mut turns = 0;
            while finished.load(Ordering::SeqCst) < 2 && turns < SPINS {
                std::thread::yield_now();
                turns += 1;
            }
        }
        finished.fetch_add(1, Ordering::SeqCst);
        Ok(group * 10)
    };
    // Act
    let results = each_group(3, vec![0, 1, 2], &work).unwrap();
    // Assert
    assert_eq!(results, [0, 10, 20]);
    assert_eq!(started.load(Ordering::SeqCst), 3);
}

#[test]
fn each_group_runs_two_groups_at_once_when_given_two_workers() {
    // Arrange
    let arrived = AtomicUsize::new(0);
    let work = |_group: usize| -> Result<bool> {
        arrived.fetch_add(1, Ordering::SeqCst);
        let mut turns = 0;
        while arrived.load(Ordering::SeqCst) < 2 && turns < SPINS {
            std::thread::yield_now();
            turns += 1;
        }
        Ok(arrived.load(Ordering::SeqCst) == 2)
    };
    // Act
    let results = each_group(2, vec![0, 1], &work).unwrap();
    // Assert
    assert_eq!(results, [true, true]);
}

#[test]
fn each_group_starts_no_group_after_a_failure_when_one_worker_runs() {
    // Arrange
    let ran = AtomicUsize::new(0);
    let work = |group: &str| -> Result<()> {
        ran.fetch_add(1, Ordering::SeqCst);
        if group == "fail" {
            return Err(Error::new(Stage::Account, "refused").with_fix("try again"));
        }
        Ok(())
    };
    // Act
    let error = each_group(1, vec!["ok", "fail", "ok"], &work).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "refused");
    assert_eq!(ran.load(Ordering::SeqCst), 2);
}

#[test]
fn each_group_returns_the_first_error_of_the_groups_when_two_workers_both_fail() {
    // Arrange
    let work = |group: usize| -> Result<()> {
        Err(Error::new(Stage::Account, format!("group {group} refused")).with_fix("try again"))
    };
    // Act
    let error = each_group(2, vec![0, 1], &work).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "group 0 refused");
}

#[test]
fn each_group_returns_nothing_when_there_are_no_groups() {
    // Arrange
    let work = |group: usize| -> Result<usize> { Ok(group) };
    // Act
    let results = each_group(4, Vec::new(), &work).unwrap();
    // Assert
    assert!(results.is_empty());
}
