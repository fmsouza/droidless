//! Windows: the error mode, locked pages, the unbiased interrupt time, a rename that replaces
//! nothing, the Credential Manager, and named pipes.

use std::path::Path;
use std::time::Duration;
use std::{io, iter, slice};

use windows_sys::Win32::Foundation::{
    ERROR_INVALID_HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
};
use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::Memory::VirtualLock;
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

use crate::cleanup::native;

/// No dialog on a crash or a critical error: the process ends instead of waiting, with its
/// memory, for someone to dismiss the dialog.
pub(crate) fn harden_process() -> io::Result<()> {
    // SAFETY: SetErrorMode takes flags and touches no memory; it returns the previous mode.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    Ok(())
}

pub(crate) fn lock_memory(bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    // SAFETY: the pointer and length describe one live allocation; VirtualLock reads no byte of it.
    if unsafe { VirtualLock(bytes.as_ptr().cast(), bytes.len()) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `MoveFileExW(from, to, 0)`: without `MOVEFILE_REPLACE_EXISTING` an existing `to` (a file, a
/// directory, a link or a junction) is `ERROR_ALREADY_EXISTS`, which is `AlreadyExists`. Without
/// `MOVEFILE_COPY_ALLOWED` it stays on one volume, as a Unix rename does. The paths are passed as
/// they are, without the `\\?\` prefix `std::fs::rename` adds to a long one, so each must be
/// shorter than `MAX_PATH` (260 characters) unless long paths are enabled.
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    let (source, target) = (native(from)?, native(to)?);
    // SAFETY: both paths are NUL-terminated UTF-16 strings that live across the call.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The interrupt time without the time spent asleep or hibernating, in 100 ns units.
pub(crate) fn awake_time() -> Duration {
    let mut ticks: u64 = 0;
    // SAFETY: `ticks` is valid to write to.
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) } == 0 {
        return Duration::ZERO;
    }
    Duration::from_nanos(ticks.saturating_mul(100))
}

/// Makes this process's standard input, output and error not inheritable, so that a child started
/// detached (the unlock agent) does not hold them open. A parent reading this process's output
/// through a pipe would otherwise wait for its end until the agent exits.
///
/// Why it is needed: std's `CreateProcessW` always passes `bInheritHandles = TRUE`, so every
/// inheritable handle of this process goes to every child, whatever that child's own stdio is.
///
/// Why other children are unaffected: std never hands a child this process's standard handles
/// themselves. For `Stdio::inherit` it hands over an inheritable duplicate
/// (`Handle::duplicate(0, true, DUPLICATE_SAME_ACCESS)` in `Stdio::to_handle`, in
/// `library/std/src/sys/process/windows.rs`; `sys/pal/windows/process.rs` before Rust 1.88).
///
/// Absent handles (`GetStdHandle` gives NULL or `INVALID_HANDLE_VALUE`) are skipped.
pub fn stop_inheriting_standard_handles() -> io::Result<()> {
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle takes a constant and touches no memory. It gives NULL when the
        // process has no such handle, and INVALID_HANDLE_VALUE when it fails; neither is closed
        // or changed.
        let handle = unsafe { GetStdHandle(which) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: SetHandleInformation changes only the handle's flags. The handle stays this
        // process's and is not closed.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
            let error = io::Error::last_os_error();
            // ERROR_INVALID_HANDLE: the value is not a kernel handle. That is a console
            // pseudo-handle (as before Windows 8, and the console subsystem still hands them out
            // in some hosts), or a stale value left in the process's parameters. Neither is a
            // kernel object a child could inherit and hold open, which a pipe always is, so there
            // is nothing to stop.
            if error.raw_os_error() != Some(ERROR_INVALID_HANDLE.cast_signed()) {
                return Err(error);
            }
        }
    }
    Ok(())
}

/// `text` as a NUL-terminated UTF-16 string, as the `W` functions take it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(iter::once(0)).collect()
}

/// The text of a NUL-terminated UTF-16 string.
///
/// # Safety
///
/// `text` must point at a readable NUL-terminated UTF-16 string.
unsafe fn from_wide(text: *const u16) -> String {
    let mut len = 0;
    // SAFETY: the string is NUL-terminated, so every unit up to and including the terminator
    // is readable.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: the `len` units before the terminator were just read.
    String::from_utf16_lossy(unsafe { slice::from_raw_parts(text, len) })
}

/// The Credential Manager: this user's generic credentials, one blob of at most 2560 bytes each,
/// kept on this machine (`CRED_PERSIST_LOCAL_MACHINE`, so they do not roam).
pub mod credentials {
    use std::ffi::c_void;
    use std::{io, ptr, slice};

    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredEnumerateW,
        CredFree, CredReadW, CredWriteW,
    };

    use super::{from_wide, wide};

    /// Memory the Credential Manager handed out, freed once when this is dropped.
    struct Freed(*const c_void);

    impl Drop for Freed {
        fn drop(&mut self) {
            // SAFETY: the pointer came from a successful CredReadW or CredEnumerateW and nothing
            // else frees it.
            unsafe { CredFree(self.0) };
        }
    }

    fn is_not_found(error: &io::Error) -> bool {
        error.raw_os_error() == Some(ERROR_NOT_FOUND.cast_signed())
    }

    fn too_large() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, "the blob is too large")
    }

    /// The credential's blob, zeroed in place once copied out.
    ///
    /// # Safety
    ///
    /// `credential` must have come from the Credential Manager and not be freed yet.
    unsafe fn take_blob(credential: &CREDENTIALW) -> io::Result<Vec<u8>> {
        let size = usize::try_from(credential.CredentialBlobSize).map_err(|_| too_large())?;
        if credential.CredentialBlob.is_null() || size == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: the caller's credential owns `size` writable bytes at CredentialBlob until it
        // is freed, and nothing else refers to them meanwhile.
        let blob = unsafe { slice::from_raw_parts_mut(credential.CredentialBlob, size) };
        let copy = blob.to_vec();
        // The bytes are a secret: they do not stay behind in freed memory.
        blob.fill(0);
        Ok(copy)
    }

    /// Creates or replaces the generic credential `target`.
    pub fn write(target: &str, blob: &[u8]) -> io::Result<()> {
        let size = u32::try_from(blob.len()).map_err(|_| too_large())?;
        let mut name = wide(target);
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            CredentialBlobSize: size,
            CredentialBlob: blob.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..CREDENTIALW::default()
        };
        // SAFETY: `credential` points at `name` (NUL-terminated) and at `size` bytes of `blob`,
        // both alive for the call; CredWriteW only reads them.
        if unsafe { CredWriteW(&raw const credential, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// The blob of the generic credential `target`; `None` when there is none.
    pub fn read(target: &str) -> io::Result<Option<Vec<u8>>> {
        let name = wide(target);
        let mut found: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `name` is NUL-terminated and alive for the call; `found` is valid to write.
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut found) } == 0 {
            let error = io::Error::last_os_error();
            return if is_not_found(&error) {
                Ok(None)
            } else {
                Err(error)
            };
        }
        let _freed = Freed(found.cast_const().cast());
        // SAFETY: a successful CredReadW set `found` to a credential that lives until `_freed`
        // drops, and nothing else refers to it.
        let blob = unsafe { take_blob(&*found) }?;
        Ok(Some(blob))
    }

    /// Deletes the generic credential `target`; whether there was one.
    pub fn delete(target: &str) -> io::Result<bool> {
        let name = wide(target);
        // SAFETY: `name` is NUL-terminated and alive for the call.
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        if is_not_found(&error) {
            Ok(false)
        } else {
            Err(error)
        }
    }

    /// The targets of this user's credentials that match `filter` (`prefix*`); empty when none
    /// do. Their blobs are zeroed before the list is freed.
    pub fn enumerate(filter: &str) -> io::Result<Vec<String>> {
        let name = wide(filter);
        let mut count: u32 = 0;
        let mut list: *mut *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `name` is NUL-terminated and alive for the call; `count` and `list` are valid
        // to write.
        if unsafe { CredEnumerateW(name.as_ptr(), 0, &raw mut count, &raw mut list) } == 0 {
            let error = io::Error::last_os_error();
            return if is_not_found(&error) {
                Ok(Vec::new())
            } else {
                Err(error)
            };
        }
        let _freed = Freed(list.cast_const().cast());
        let count = usize::try_from(count).map_err(|_| too_large())?;
        if list.is_null() || count == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: a successful CredEnumerateW set `list` to `count` credential pointers that live
        // until `_freed` drops.
        let credentials = unsafe { slice::from_raw_parts(list, count) };
        let mut targets = Vec::with_capacity(count);
        for &credential in credentials {
            if credential.is_null() {
                continue;
            }
            // SAFETY: each pointer in the list is a credential alive until `_freed` drops, and
            // nothing else refers to it.
            let credential = unsafe { &*credential };
            // SAFETY: as above; the blob is wiped, not kept.
            drop(unsafe { take_blob(credential) });
            if !credential.TargetName.is_null() {
                // SAFETY: a credential's TargetName is a NUL-terminated UTF-16 string inside the
                // list's memory.
                targets.push(unsafe { from_wide(credential.TargetName) });
            }
        }
        Ok(targets)
    }
}

/// Named pipes, the unlock agent's transport on Windows, and the user and logon session of the
/// process at either end of one.
///
/// Both ends are opened for overlapped I/O (`FILE_FLAG_OVERLAPPED`), so that each read, write and
/// wait for a client can give up: a synchronous pipe handle has no timeout. An operation that
/// gives up is cancelled (`CancelIoEx`) and then waited for (`GetOverlappedResult` with
/// `bWait = TRUE`), so the system never uses an `OVERLAPPED` or a buffer that has gone.
pub mod pipe {
    use std::io::{self, Read, Write};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;
    use std::{mem, ptr};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_BROKEN_PIPE, ERROR_INSUFFICIENT_BUFFER, ERROR_IO_PENDING,
        ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, FALSE, GENERIC_READ,
        GENERIC_WRITE, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree, TRUE, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_STATISTICS,
        TOKEN_USER, TokenStatistics, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT, WriteFile,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
        GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetCurrentProcess, INFINITE, OpenProcess, OpenProcessToken,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, SetEvent, WaitForMultipleObjects,
        WaitForSingleObject,
    };
    use windows_sys::core::BOOL;

    use super::{from_wide, wide};

    /// The size each of a pipe's two buffers is created with. Advisory (`CreateNamedPipeW`): a
    /// larger write still goes through, as the other end reads.
    const BUFFER: u32 = 64 * 1024;
    /// How many times `connect` waits for a free instance of a busy pipe, and how long each time.
    const BUSY_TRIES: u32 = 3;
    const BUSY_WAIT_MS: u32 = 200;

    /// A kernel handle this code opened, closed once (`CloseHandle`) when dropped.
    #[derive(Debug)]
    struct Handle(HANDLE);

    // SAFETY: a kernel handle is an index into the process's handle table, not memory: any thread
    // may use it or close it.
    unsafe impl Send for Handle {}
    // SAFETY: as above; every call this module makes on a shared handle (waits, `SetEvent`,
    // `GetNamedPipe*ProcessId`) is safe from several threads at once.
    unsafe impl Sync for Handle {}

    impl Handle {
        /// `raw`, or the calling thread's last error when it is NULL or `INVALID_HANDLE_VALUE`:
        /// each API returns one of the two on failure, and neither may be closed.
        fn checked(raw: HANDLE) -> io::Result<Self> {
            if raw.is_null() || raw == INVALID_HANDLE_VALUE {
                Err(io::Error::last_os_error())
            } else {
                Ok(Self(raw))
            }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is valid, was opened by this module, and is closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Memory the system allocated with `LocalAlloc` and handed over, freed once (`LocalFree`)
    /// when dropped: a security descriptor, or a SID's text.
    #[derive(Debug)]
    struct LocalMemory(HLOCAL);

    // SAFETY: the memory is owned by this value alone and only read after it is created.
    unsafe impl Send for LocalMemory {}
    // SAFETY: as above; shared use only reads it.
    unsafe impl Sync for LocalMemory {}

    impl Drop for LocalMemory {
        fn drop(&mut self) {
            // SAFETY: the pointer came from the API that allocated it (which says to free it with
            // LocalFree) and nothing else frees it. LocalFree accepts NULL.
            unsafe { LocalFree(self.0) };
        }
    }

    impl LocalMemory {
        /// The self-relative security descriptor that `sddl` describes
        /// (`ConvertStringSecurityDescriptorToSecurityDescriptorW`, freed with `LocalFree`).
        fn security_descriptor(sddl: &str) -> io::Result<Self> {
            let text = wide(sddl);
            let mut descriptor = ptr::null_mut();
            // SAFETY: `text` is NUL-terminated and alive for the call; `descriptor` is valid to
            // write; the size is optional and not asked for.
            let converted = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    text.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                )
            };
            if converted == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(descriptor))
        }
    }

    /// A manual-reset event, not signalled. Manual reset, so that `GetOverlappedResult` with
    /// `bWait = TRUE` still finds it set after a wait has seen it.
    fn event() -> io::Result<Handle> {
        // SAFETY: no attributes and no name; CreateEventW returns NULL on failure.
        Handle::checked(unsafe { CreateEventW(ptr::null(), TRUE, FALSE, ptr::null()) })
    }

    /// A timeout in whole milliseconds, rounded up; `INFINITE` for none. Zero is refused, as
    /// `std` refuses it for sockets.
    fn millis(timeout: Option<Duration>) -> io::Result<u32> {
        let Some(timeout) = timeout else {
            return Ok(INFINITE);
        };
        if timeout.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a timeout of zero cannot be set",
            ));
        }
        let rounded = timeout.as_nanos().div_ceil(1_000_000);
        Ok(u32::try_from(rounded).map_or(INFINITE - 1, |ms| ms.min(INFINITE - 1)))
    }

    fn is_error(error: &io::Error, code: u32) -> bool {
        error.raw_os_error() == Some(code.cast_signed())
    }

    /// How an overlapped operation ended, when it did not fail.
    #[derive(Debug)]
    enum Ended {
        /// It completed, with this many bytes.
        Done(u32),
        /// It was cancelled (`ERROR_OPERATION_ABORTED`) because the wait ran out (`TimedOut`) or
        /// was woken (`Interrupted`): `cause` says which. `transferred` is what
        /// `GetOverlappedResult` reported, which Microsoft does not document for a cancelled write
        /// the other end has partly read.
        Cancelled { transferred: u32, cause: io::Error },
    }

    /// Runs one overlapped operation on `file`, which `start` begins with the `OVERLAPPED` it is
    /// given (whose event is `done`), and waits for it at most `timeout` ms, or until `woken` is
    /// signalled.
    ///
    /// An operation that is not done in time is cancelled (`CancelIoEx`, which fails with
    /// `ERROR_NOT_FOUND` when it finished meanwhile) and then waited for (`GetOverlappedResult`,
    /// `bWait = TRUE`), whatever the cancel said, so this returns only once the system is done
    /// with the `OVERLAPPED` and the buffer. An operation that finished before the cancel took
    /// effect is `Done`.
    ///
    /// # Safety
    ///
    /// `file` must be a handle opened with `FILE_FLAG_OVERLAPPED`. `start` must begin at most
    /// one operation on `file`, with the `OVERLAPPED` it is given and buffers that outlive this
    /// call, and return that API's result.
    unsafe fn overlapped(
        file: HANDLE,
        done: &Handle,
        woken: Option<&Handle>,
        timeout: u32,
        start: impl FnOnce(*mut OVERLAPPED) -> BOOL,
    ) -> io::Result<Ended> {
        let mut operation = OVERLAPPED {
            hEvent: done.0,
            ..OVERLAPPED::default()
        };
        if start(&raw mut operation) == 0 {
            let error = io::Error::last_os_error();
            if !is_error(&error, ERROR_IO_PENDING) {
                // Failed at once: nothing is pending, and the event is not set.
                return Err(error);
            }
        }
        // Pending, or done already: either way `done` is set once it completes. ReadFile,
        // WriteFile and ConnectNamedPipe reset it as they begin (OVERLAPPED, hEvent).
        let handles = [done.0, woken.map_or(ptr::null_mut(), |woken| woken.0)];
        let count = if woken.is_some() { 2 } else { 1 };
        // SAFETY: the first `count` handles are valid events, alive for the call.
        let waited = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), FALSE, timeout) };
        let mut transferred: u32 = 0;
        if waited == WAIT_OBJECT_0 {
            // SAFETY: `operation` is the OVERLAPPED of an operation on `file`, complete (its event
            // is set), so the wait returns at once; `transferred` is valid to write.
            let finished = unsafe {
                GetOverlappedResult(file, &raw const operation, &raw mut transferred, TRUE)
            };
            return if finished == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(Ended::Done(transferred))
            };
        }
        // Read before the cancel, which may change the last error.
        let cause = if waited == WAIT_TIMEOUT {
            io::Error::from(io::ErrorKind::TimedOut)
        } else if waited == WAIT_OBJECT_0 + 1 {
            io::Error::new(io::ErrorKind::Interrupted, "the pipe's listener was woken")
        } else {
            io::Error::last_os_error()
        };
        // SAFETY: cancels only this operation on `file`; a failure (ERROR_NOT_FOUND: it is
        // complete already) changes nothing below.
        unsafe { CancelIoEx(file, &raw const operation) };
        // SAFETY: with bWait = TRUE this returns only once the operation is complete, cancelled
        // or not, so `operation` and the buffer stay in place until the system is done with them.
        let finished =
            unsafe { GetOverlappedResult(file, &raw const operation, &raw mut transferred, TRUE) };
        if finished != 0 {
            return Ok(Ended::Done(transferred));
        }
        let error = io::Error::last_os_error();
        if is_error(&error, ERROR_OPERATION_ABORTED) {
            return Ok(Ended::Cancelled { transferred, cause });
        }
        Err(error)
    }

    /// One end of a named pipe, either the server's or the client's.
    #[derive(Debug)]
    pub struct PipeStream {
        pipe: Handle,
        read_done: Handle,
        write_done: Handle,
        /// In milliseconds; `INFINITE` for none.
        read_timeout: AtomicU32,
        write_timeout: AtomicU32,
        /// Set once a write timed out: part of it may have gone, so nothing more is written.
        write_broken: AtomicBool,
    }

    impl PipeStream {
        fn new(pipe: Handle) -> io::Result<Self> {
            Ok(Self {
                pipe,
                read_done: event()?,
                write_done: event()?,
                read_timeout: AtomicU32::new(INFINITE),
                write_timeout: AtomicU32::new(INFINITE),
                write_broken: AtomicBool::new(false),
            })
        }

        /// Connects to the local pipe `name`: `NotFound` (`ERROR_FILE_NOT_FOUND`) when no pipe
        /// has that name. When every instance is busy it waits for one (`WaitNamedPipeW`), a few
        /// times. The server may identify this process but not impersonate it
        /// (`SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS`).
        pub fn connect(name: &str) -> io::Result<Self> {
            let path = wide(name);
            let mut tries = 0;
            loop {
                // SAFETY: `path` is NUL-terminated and alive for the call; no security
                // attributes and no template. CreateFileW returns INVALID_HANDLE_VALUE on failure.
                let raw = unsafe {
                    CreateFileW(
                        path.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        0,
                        ptr::null(),
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
                        ptr::null_mut(),
                    )
                };
                match Handle::checked(raw) {
                    Ok(pipe) => return Self::new(pipe),
                    Err(error) if is_error(&error, ERROR_PIPE_BUSY) && tries < BUSY_TRIES => {
                        tries += 1;
                        // SAFETY: `path` is NUL-terminated and alive for the call. A failure (the
                        // wait ran out, or the pipe went) is left for the next CreateFileW to say.
                        unsafe { WaitNamedPipeW(path.as_ptr(), BUSY_WAIT_MS) };
                    }
                    Err(error) => return Err(error),
                }
            }
        }

        /// The process at the client end, as it was when it opened the pipe
        /// (`GetNamedPipeClientProcessId`).
        pub fn client_process(&self) -> io::Result<u32> {
            let mut pid: u32 = 0;
            // SAFETY: `pipe` is a valid pipe handle; `pid` is valid to write.
            if unsafe { GetNamedPipeClientProcessId(self.pipe.0, &raw mut pid) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(pid)
        }

        /// The process at the server end (`GetNamedPipeServerProcessId`).
        pub fn server_process(&self) -> io::Result<u32> {
            let mut pid: u32 = 0;
            // SAFETY: `pipe` is a valid pipe handle; `pid` is valid to write.
            if unsafe { GetNamedPipeServerProcessId(self.pipe.0, &raw mut pid) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(pid)
        }

        /// How long a read waits before it fails with `TimedOut`; `None` for ever. Zero is
        /// refused.
        pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
            self.read_timeout.store(millis(timeout)?, Ordering::Relaxed);
            Ok(())
        }

        /// How long a write waits before it fails with `TimedOut`, after which every write fails;
        /// `None` for ever. Zero is refused.
        pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
            self.write_timeout
                .store(millis(timeout)?, Ordering::Relaxed);
            Ok(())
        }
    }

    impl Read for PipeStream {
        /// The end of the stream (0) once the other end has closed (`ERROR_BROKEN_PIPE`), after
        /// what it wrote has been read.
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let length = u32::try_from(buf.len()).unwrap_or(u32::MAX);
            let pipe = self.pipe.0;
            let timeout = self.read_timeout.load(Ordering::Relaxed);
            let start = |started: *mut OVERLAPPED| {
                // SAFETY: `buf` has `length` writable bytes. The byte count is NULL, as ReadFile
                // asks with an OVERLAPPED; it comes from GetOverlappedResult.
                unsafe { ReadFile(pipe, buf.as_mut_ptr(), length, ptr::null_mut(), started) }
            };
            // SAFETY: `pipe` was opened with FILE_FLAG_OVERLAPPED; `start` begins one read into
            // `buf`, which outlives the call.
            let read = unsafe { overlapped(pipe, &self.read_done, None, timeout, start) };
            match read {
                // A cancelled read may still have taken bytes (a byte-mode read completes as soon
                // as any data is there); they are returned, not lost.
                Ok(
                    Ended::Done(read)
                    | Ended::Cancelled {
                        transferred: read, ..
                    },
                ) if read > 0 => usize::try_from(read).map_err(io::Error::other),
                Ok(Ended::Done(_)) => Ok(0),
                Ok(Ended::Cancelled { cause, .. }) => Err(cause),
                Err(error) if is_error(&error, ERROR_BROKEN_PIPE) => Ok(0),
                Err(error) => Err(error),
            }
        }
    }

    impl Write for PipeStream {
        /// `BrokenPipe` (`ERROR_NO_DATA`, `ERROR_BROKEN_PIPE`) once the other end has closed.
        /// A write that times out is `TimedOut`, and every write after it is `BrokenPipe`: the
        /// cancelled write may have sent part of `buf`, and how much is not documented for a
        /// pipe the other end has partly read, so the stream cannot carry whole frames any more.
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.write_broken.load(Ordering::Relaxed) {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "an earlier write to the pipe timed out",
                ));
            }
            if buf.is_empty() {
                return Ok(0);
            }
            let length = u32::try_from(buf.len()).unwrap_or(u32::MAX);
            let pipe = self.pipe.0;
            let timeout = self.write_timeout.load(Ordering::Relaxed);
            let start = |started: *mut OVERLAPPED| {
                // SAFETY: `buf` has `length` readable bytes. The byte count is NULL, as WriteFile
                // asks with an OVERLAPPED; it comes from GetOverlappedResult.
                unsafe { WriteFile(pipe, buf.as_ptr(), length, ptr::null_mut(), started) }
            };
            // SAFETY: `pipe` was opened with FILE_FLAG_OVERLAPPED; `start` begins one write from
            // `buf`, which outlives the call.
            match unsafe { overlapped(pipe, &self.write_done, None, timeout, start) }? {
                Ended::Done(written) => usize::try_from(written).map_err(io::Error::other),
                Ended::Cancelled { cause, .. } => {
                    self.write_broken.store(true, Ordering::Relaxed);
                    Err(cause)
                }
            }
        }

        /// Nothing to do: a write is in the pipe once it returns. (`FlushFileBuffers` would wait
        /// for the other end to read it all, with no timeout.)
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The server end of a named pipe: one instance always waits for the next client.
    #[derive(Debug)]
    pub struct PipeListener {
        name: Vec<u16>,
        /// Kept for every later instance, which must have the same.
        descriptor: LocalMemory,
        /// The instance the next client connects to.
        waiting: Mutex<Option<Handle>>,
        /// Set by `wake`, and never reset.
        woken: Handle,
    }

    impl PipeListener {
        /// Creates the pipe `name`: open to this user's SID alone (the SDDL
        /// `D:P(A;;GA;;;<SID>)`), refused to remote clients (`PIPE_REJECT_REMOTE_CLIENTS`), and
        /// only when no pipe of that name exists (`FILE_FLAG_FIRST_PIPE_INSTANCE`): otherwise
        /// `PermissionDenied` (`ERROR_ACCESS_DENIED`).
        pub fn bind(name: &str) -> io::Result<Self> {
            let descriptor =
                LocalMemory::security_descriptor(&format!("D:P(A;;GA;;;{})", user_sid()?))?;
            let woken = event()?;
            let name = wide(name);
            let first = instance(&name, &descriptor, true)?;
            Ok(Self {
                name,
                descriptor,
                waiting: Mutex::new(Some(first)),
                woken,
            })
        }

        /// The next client. The instance it connected to is handed over, and a new one is made
        /// to wait for the client after, before this returns. `Interrupted` once `wake` was
        /// called and no client is there.
        pub fn accept(&self) -> io::Result<PipeStream> {
            let taken = self
                .waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let pipe = match taken {
                Some(pipe) => pipe,
                None => instance(&self.name, &self.descriptor, false)?,
            };
            match self.connect(&pipe) {
                Ok(()) => {
                    // Failing that, the next accept makes it.
                    self.keep(instance(&self.name, &self.descriptor, false).ok());
                    PipeStream::new(pipe)
                }
                Err(error) => {
                    // SAFETY: `pipe` is a server instance with no operation pending.
                    // DisconnectNamedPipe drops whatever client it had and readies it for the next.
                    if unsafe { DisconnectNamedPipe(pipe.0) } == 0 {
                        // A new instance first, so that the name never goes away.
                        self.keep(instance(&self.name, &self.descriptor, false).ok());
                        drop(pipe);
                    } else {
                        self.keep(Some(pipe));
                    }
                    Err(error)
                }
            }
        }

        /// Makes a waiting `accept` return `Interrupted`, and every later one that would wait.
        /// An event, not a connection to the pipe: it cannot find the pipe busy, and it is not
        /// lost when no `accept` is waiting yet.
        pub fn wake(&self) {
            // SAFETY: `woken` is a valid event handle.
            unsafe { SetEvent(self.woken.0) };
        }

        /// Waits for a client on `pipe`, or for `wake`.
        fn connect(&self, pipe: &Handle) -> io::Result<()> {
            let connected = event()?;
            let file = pipe.0;
            let start = |started: *mut OVERLAPPED| {
                // SAFETY: `file` is a server instance; `started` is the OVERLAPPED of this one
                // operation.
                unsafe { ConnectNamedPipe(file, started) }
            };
            // SAFETY: `file` is an instance created with FILE_FLAG_OVERLAPPED; `start` begins one
            // ConnectNamedPipe, which uses no buffer.
            let result =
                unsafe { overlapped(file, &connected, Some(&self.woken), INFINITE, start) };
            match result {
                Ok(Ended::Done(_)) => Ok(()),
                Ok(Ended::Cancelled { cause, .. }) => Err(cause),
                // A client connected between CreateNamedPipeW and ConnectNamedPipe: a good
                // connection, though the call failed (ConnectNamedPipe).
                Err(error) if is_error(&error, ERROR_PIPE_CONNECTED) => Ok(()),
                Err(error) => Err(error),
            }
        }

        /// Makes `pipe` the instance that waits, unless one does already.
        fn keep(&self, pipe: Option<Handle>) {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            if waiting.is_none() {
                *waiting = pipe;
            }
        }
    }

    /// A new instance of the pipe `name`, duplex, in byte mode, for local clients only, with
    /// `descriptor` (`CreateNamedPipeW`, INVALID_HANDLE_VALUE on failure). Only the first one is
    /// created with `FILE_FLAG_FIRST_PIPE_INSTANCE`.
    fn instance(name: &[u16], descriptor: &LocalMemory, first: bool) -> io::Result<Handle> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(mem::size_of::<SECURITY_ATTRIBUTES>())
                .map_err(io::Error::other)?,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: FALSE,
        };
        let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: `name` is NUL-terminated; `attributes` and the descriptor it points at are
        // alive for the call, which only reads them.
        Handle::checked(unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &raw const attributes,
            )
        })
    }

    /// A process's token, for queries (`OpenProcessToken`; the process handle needs
    /// `PROCESS_QUERY_LIMITED_INFORMATION`).
    fn token_of(process: HANDLE) -> io::Result<Handle> {
        let mut raw = ptr::null_mut();
        // SAFETY: `process` is a valid process handle (or the current process's pseudo-handle);
        // `raw` is valid to write.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Handle::checked(raw)
    }

    fn current_token() -> io::Result<Handle> {
        // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing and is not
        // wrapped in a `Handle`.
        token_of(unsafe { GetCurrentProcess() })
    }

    /// A token's `TOKEN_USER` (`GetTokenInformation`, `TokenUser`), in memory aligned for it:
    /// the SID it points at lives in the same buffer.
    struct UserSid(Vec<u64>);

    impl UserSid {
        fn of(token: &Handle) -> io::Result<Self> {
            let mut needed: u32 = 0;
            // SAFETY: a NULL buffer of length 0 only asks for the size, which is written to
            // `needed`; the call then fails with ERROR_INSUFFICIENT_BUFFER.
            let sized = unsafe {
                GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &raw mut needed)
            };
            if sized == 0 {
                let error = io::Error::last_os_error();
                if !is_error(&error, ERROR_INSUFFICIENT_BUFFER) {
                    return Err(error);
                }
            }
            let bytes = usize::try_from(needed)
                .map_err(io::Error::other)?
                .max(mem::size_of::<TOKEN_USER>());
            let mut buffer = vec![0_u64; bytes.div_ceil(mem::size_of::<u64>())];
            let length = buffer
                .len()
                .checked_mul(mem::size_of::<u64>())
                .and_then(|length| u32::try_from(length).ok())
                .ok_or_else(|| io::Error::other("a token's user is too large"))?;
            // SAFETY: `buffer` has `length` writable bytes, aligned to 8, which TOKEN_USER (a
            // pointer and a u32) needs; `needed` is valid to write.
            let filled = unsafe {
                GetTokenInformation(
                    token.0,
                    TokenUser,
                    buffer.as_mut_ptr().cast(),
                    length,
                    &raw mut needed,
                )
            };
            if filled == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(buffer))
        }

        /// The user's SID, inside this buffer.
        fn sid(&self) -> PSID {
            let user = self.0.as_ptr().cast::<TOKEN_USER>();
            // SAFETY: the buffer is aligned for TOKEN_USER, at least that large, and holds the
            // one GetTokenInformation wrote.
            unsafe { (*user).User.Sid }
        }
    }

    /// This process's user, as a string SID (`S-1-5-21-…`; `ConvertSidToStringSidW`, the text
    /// freed with `LocalFree`).
    pub fn user_sid() -> io::Result<String> {
        let user = UserSid::of(&current_token()?)?;
        let mut text = ptr::null_mut();
        // SAFETY: the SID is valid and lives in `user` for the call; `text` is valid to write.
        if unsafe { ConvertSidToStringSidW(user.sid(), &raw mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _freed = LocalMemory(text.cast());
        // SAFETY: a successful call set `text` to a NUL-terminated string, alive until `_freed`
        // drops.
        Ok(unsafe { from_wide(text) })
    }

    /// A process, held open: as long as this lives its PID names this process and no other, even
    /// after it exits (a process object, and its PID, live until its last handle is closed;
    /// `OpenProcess`).
    #[derive(Debug)]
    pub struct Process {
        handle: Handle,
    }

    impl Process {
        /// Opens the process `pid` for queries and for waiting on its end
        /// (`PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE`).
        pub fn open(pid: u32) -> io::Result<Self> {
            // SAFETY: OpenProcess takes plain values and touches no memory of ours; it returns
            // NULL on failure.
            let raw = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    FALSE,
                    pid,
                )
            };
            Ok(Self {
                handle: Handle::checked(raw)?,
            })
        }

        /// Whether the process has not exited: a process object is signalled when it ends, so a
        /// wait of 0 ms times out (`WAIT_TIMEOUT`) while it runs (`WaitForSingleObject`).
        pub fn running(&self) -> io::Result<bool> {
            // SAFETY: the handle is valid and was opened with SYNCHRONIZE, which a wait needs.
            let waited = unsafe { WaitForSingleObject(self.handle.0, 0) };
            if waited == WAIT_TIMEOUT {
                Ok(true)
            } else if waited == WAIT_OBJECT_0 {
                Ok(false)
            } else {
                Err(io::Error::last_os_error())
            }
        }

        /// Whether the process runs as this process's user: the user SIDs of the two tokens are
        /// equal (`EqualSid`). An error when its token cannot be opened.
        pub fn same_user(&self) -> io::Result<bool> {
            let ours = UserSid::of(&current_token()?)?;
            let theirs = UserSid::of(&token_of(self.handle.0)?)?;
            // SAFETY: both SIDs are valid and live in their buffers for the call.
            Ok(unsafe { EqualSid(ours.sid(), theirs.sid()) } != 0)
        }

        /// The process's logon session: its token's `TokenStatistics.AuthenticationId`, high part
        /// first.
        pub fn logon_id(&self) -> io::Result<u64> {
            let token = token_of(self.handle.0)?;
            let mut statistics = TOKEN_STATISTICS::default();
            let size =
                u32::try_from(mem::size_of::<TOKEN_STATISTICS>()).map_err(io::Error::other)?;
            let mut written: u32 = 0;
            // SAFETY: `statistics` is a writable TOKEN_STATISTICS of `size` bytes; `written` is
            // valid to write.
            let read = unsafe {
                GetTokenInformation(
                    token.0,
                    TokenStatistics,
                    (&raw mut statistics).cast(),
                    size,
                    &raw mut written,
                )
            };
            if read == 0 {
                return Err(io::Error::last_os_error());
            }
            let id = statistics.AuthenticationId;
            Ok((u64::from(id.HighPart.cast_unsigned()) << 32) | u64::from(id.LowPart))
        }
    }

    /// Whether the process `pid` runs as this process's user (`Process::same_user`). An error
    /// when the process or its token cannot be opened.
    pub fn same_user(pid: u32) -> io::Result<bool> {
        Process::open(pid)?.same_user()
    }

    /// The logon session of the process `pid` (`Process::logon_id`).
    pub fn logon_id(pid: u32) -> io::Result<u64> {
        Process::open(pid)?.logon_id()
    }
}

#[cfg(test)]
#[path = "windows_test.rs"]
mod tests;
