//! A small worker pool: groups of work run a few at a time, the results kept in the groups' order.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use droidless_core::{Error, Result, Stage};

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn thread_error(cause: &str) -> Error {
    Error::new(Stage::Run, cause).with_fix("try again; if it keeps failing, report it")
}

/// Runs `work` on each group, `workers` at a time, and returns the results in the groups' order.
/// After a failure no further group starts; the first error is returned.
///
/// # Errors
///
/// Fails with the error of the first group, in the groups' order, that failed; in the `run` stage
/// when a worker cannot start or stops without an answer.
pub(crate) fn each_group<T: Send, R: Send>(
    workers: usize,
    groups: Vec<T>,
    work: &(dyn Fn(T) -> Result<R> + Sync),
) -> Result<Vec<R>> {
    let count = groups.len();
    let workers = workers.max(1).min(count);
    if workers <= 1 {
        return groups.into_iter().map(work).collect();
    }
    let queue = Mutex::new(groups.into_iter().enumerate().collect::<VecDeque<_>>());
    let results: Mutex<Vec<Option<Result<R>>>> = Mutex::new((0..count).map(|_| None).collect());
    let failed = AtomicBool::new(false);
    let mut stopped = None;
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers {
            let spawned = thread::Builder::new().spawn_scoped(scope, || {
                while !failed.load(Ordering::SeqCst) {
                    let Some((index, group)) = locked(&queue).pop_front() else {
                        return;
                    };
                    let result = work(group);
                    if result.is_err() {
                        failed.store(true, Ordering::SeqCst);
                    }
                    if let Some(slot) = locked(&results).get_mut(index) {
                        *slot = Some(result);
                    }
                }
            });
            match spawned {
                Ok(handle) => handles.push(handle),
                Err(error) => {
                    failed.store(true, Ordering::SeqCst);
                    stopped = Some(thread_error(&format!("a worker could not start: {error}")));
                    break;
                }
            }
        }
        for handle in handles {
            if handle.join().is_err() {
                failed.store(true, Ordering::SeqCst);
                stopped = Some(thread_error("a worker stopped without an answer"));
            }
        }
    });
    let mut done = Vec::with_capacity(count);
    for slot in results.into_inner().unwrap_or_else(PoisonError::into_inner) {
        match slot {
            Some(Ok(result)) => done.push(result),
            Some(Err(error)) => return Err(error),
            None => {
                return Err(stopped.unwrap_or_else(|| thread_error("a group was never run")));
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
#[path = "pool_test.rs"]
mod tests;
