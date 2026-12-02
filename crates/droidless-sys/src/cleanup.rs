//! Removing secret files and ending child process groups when droidless is killed: SIGINT,
//! SIGTERM and SIGHUP on Unix, a console control event (Ctrl-C, Ctrl-Break, the window closing,
//! logoff, shutdown) on Windows.
//!
//! The handler runs where almost nothing is allowed (a Unix signal handler; on Windows a thread the
//! system starts while the others keep running), so it touches only what was built before: a fixed
//! table of `SLOTS` paths, each in the form the system call takes, and `SLOTS` pids, every one
//! behind an atomic. It allocates nothing and takes no lock.
//!
//! A path slot moves `FREE → WRITING → READY` when a file is registered: the path is written while
//! the slot is `WRITING`, which only its registrant can see, and published with a release store of
//! `READY`. The handler claims a `READY` slot with an acquire compare-and-swap to `CLEANING`, so it
//! never reads a half-written path, and a guard dropped on another thread meanwhile cannot free the
//! path under it: the guard's own swap from `READY` fails, and it leaves the slot alone, as the
//! process is ending.

use std::cell::UnsafeCell;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

/// A path in the form the system calls take it.
pub(crate) use os::native;

/// How many files, and how many child groups, can be held at once.
const SLOTS: usize = 16;

/// A path slot nobody holds.
const FREE: u8 = 0;
/// A path slot whose holder is writing or freeing its path; nobody else reads it.
const WRITING: u8 = 1;
/// A path slot whose path is complete; the handler may remove the file.
const READY: u8 = 2;
/// A path slot the handler has claimed; the process is ending.
const CLEANING: u8 = 3;

/// One file to remove when droidless is killed.
struct FileSlot {
    state: AtomicU8,
    path: UnsafeCell<Option<os::Native>>,
}

// SAFETY: `path` is written only by the thread that moved `state` from `FREE` or `READY` to
// `WRITING`, and read only by the thread that moved it from `READY` to `CLEANING` (or by a guard
// that owns the slot); `state`'s release and acquire order those accesses, so no two threads
// touch `path` at once.
unsafe impl Sync for FileSlot {}

static FILES: [FileSlot; SLOTS] = [const {
    FileSlot {
        state: AtomicU8::new(FREE),
        path: UnsafeCell::new(None),
    }
}; SLOTS];

/// The leaders of the process groups to end when droidless is killed; 0 is a free slot.
static GROUPS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

/// Installs the handlers, once: SIGINT, SIGTERM and SIGHUP on Unix (a signal the process was
/// started ignoring, as under `nohup`, stays ignored), `SetConsoleCtrlHandler` on Windows. The
/// handler removes every registered file, ends every watched group (Unix), then lets the signal
/// end the process as it would have, so its exit status still says it was killed.
///
/// Best effort: a system that refuses leaves the default handling in place.
pub fn install() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(os::install);
}

/// A file registered with [`remove_on_signal`]; dropping it unregisters the file (and leaves it on
/// disk). Remove the file first and then drop the guard: a signal between the two only finds the
/// file already gone.
#[derive(Debug)]
#[must_use = "dropping the guard unregisters the file"]
pub struct FileGuard {
    slot: usize,
}

/// Registers `path` (made absolute against the current directory now, so a later change of
/// directory does not change which file is removed) to be removed if droidless is killed. Register
/// before the file is written. Fails when the path holds a NUL or `SLOTS` files are already held.
pub fn remove_on_signal(path: &Path) -> io::Result<FileGuard> {
    let native = os::native(&std::path::absolute(path)?)?;
    for (index, slot) in FILES.iter().enumerate() {
        if slot
            .state
            .compare_exchange(FREE, WRITING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            // SAFETY: this thread moved the slot to `WRITING`, so nobody else reads or writes
            // `path` until the release store below publishes it.
            unsafe { *slot.path.get() = Some(native) };
            slot.state.store(READY, Ordering::Release);
            return Ok(FileGuard { slot: index });
        }
    }
    Err(io::Error::new(
        io::ErrorKind::QuotaExceeded,
        format!("droidless already holds {SLOTS} files to remove if it is killed"),
    ))
}

impl Drop for FileGuard {
    fn drop(&mut self) {
        let Some(slot) = FILES.get(self.slot) else {
            return;
        };
        if slot
            .state
            .compare_exchange(READY, WRITING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            // SAFETY: this thread moved the slot to `WRITING`, so nobody else reads or writes
            // `path` until the release store below frees the slot.
            unsafe { *slot.path.get() = None };
            slot.state.store(FREE, Ordering::Release);
        }
    }
}

/// Whether `path` (made absolute as [`remove_on_signal`] makes it) is registered to be removed if
/// droidless is killed. For tests of the code that registers a file: while it compares, it holds
/// each ready slot, which the handler then skips.
#[doc(hidden)]
#[must_use]
pub fn is_registered(path: &Path) -> bool {
    let Ok(wanted) = std::path::absolute(path).and_then(|path| os::native(&path)) else {
        return false;
    };
    FILES.iter().any(|slot| {
        if slot
            .state
            .compare_exchange(READY, WRITING, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        // SAFETY: this thread moved the slot to `WRITING`, so nobody else reads or writes `path`
        // until the release store below makes it ready again.
        let same = unsafe { (*slot.path.get()).as_ref() } == Some(&wanted);
        slot.state.store(READY, Ordering::Release);
        same
    })
}

/// Registers the process group led by `pid` (a child started in its own session) to get SIGTERM
/// if droidless is killed. A pid of 0 or 1 is ignored: `kill(-1, …)` would signal every process
/// the user owns. With every slot held the group is not watched. Windows has no process groups;
/// there the pid is held but nothing is sent.
pub fn watch_group(pid: u32) {
    if pid <= 1 {
        return;
    }
    let _ = GROUPS.iter().any(|group| {
        group
            .compare_exchange(0, pid, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    });
}

/// Stops watching the process group led by `pid`, once it has ended.
pub fn forget_group(pid: u32) {
    if pid <= 1 {
        return;
    }
    let _ = GROUPS.iter().any(|group| {
        group
            .compare_exchange(pid, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    });
}

/// The handler's work, safe in a signal handler: claims every registered path and passes it to
/// `remove`, then passes every watched group to `end`.
fn clean_up(remove: impl Fn(&os::Native), end: impl Fn(u32)) {
    for slot in &FILES {
        if slot
            .state
            .compare_exchange(READY, CLEANING, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            // SAFETY: this thread moved the slot to `CLEANING`; it never leaves that state, so
            // nobody writes or frees `path` while it is read here.
            if let Some(path) = unsafe { (*slot.path.get()).as_ref() } {
                remove(path);
            }
        }
    }
    for group in &GROUPS {
        let pid = group.load(Ordering::Acquire);
        if pid > 1 {
            end(pid);
        }
    }
}

pub(crate) use os::process_alive;

#[cfg(test)]
#[path = "cleanup_test.rs"]
mod tests;
