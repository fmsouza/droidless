//! Windows: the error mode, locked pages, the unbiased interrupt time and the Credential Manager.

use std::io;
use std::time::Duration;

use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::Memory::VirtualLock;
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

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

/// The interrupt time without the time spent asleep or hibernating, in 100 ns units.
pub(crate) fn awake_time() -> Duration {
    let mut ticks: u64 = 0;
    // SAFETY: `ticks` is valid to write to.
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) } == 0 {
        return Duration::ZERO;
    }
    Duration::from_nanos(ticks.saturating_mul(100))
}

/// The Credential Manager: this user's generic credentials, one blob of at most 2560 bytes each,
/// kept on this machine (`CRED_PERSIST_LOCAL_MACHINE`, so they do not roam).
pub mod credentials {
    use std::ffi::c_void;
    use std::{io, iter, ptr, slice};

    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredEnumerateW,
        CredFree, CredReadW, CredWriteW,
    };

    /// Memory the Credential Manager handed out, freed once when this is dropped.
    struct Freed(*const c_void);

    impl Drop for Freed {
        fn drop(&mut self) {
            // SAFETY: the pointer came from a successful CredReadW or CredEnumerateW and nothing
            // else frees it.
            unsafe { CredFree(self.0) };
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(iter::once(0)).collect()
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
