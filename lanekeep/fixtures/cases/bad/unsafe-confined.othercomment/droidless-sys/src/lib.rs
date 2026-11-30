pub fn read(p: *const u8, q: *const u8) -> u8 {
    // SAFETY: p points at one initialised byte the caller owns.
    let a = unsafe { *p };
    // q is read too.
    let b = unsafe { *q };
    a ^ b
}
