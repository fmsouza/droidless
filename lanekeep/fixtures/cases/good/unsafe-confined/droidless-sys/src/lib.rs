pub fn read(p: *const u8) -> u8 {
    // SAFETY: p points at one initialised byte the caller owns.
    unsafe { *p }
}
