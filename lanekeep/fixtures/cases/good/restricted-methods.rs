fn f(c: &dyn Clock, t: Duration) -> Duration {
    c.monotonic() - t
}
