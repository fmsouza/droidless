//! Windows: the error mode, locked pages and the unbiased interrupt time.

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
