fn age(started: std::time::Instant) -> std::time::Duration {
    Instant::elapsed(&started)
}
