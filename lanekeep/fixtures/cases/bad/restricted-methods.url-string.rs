fn url(started: std::time::Instant) -> String {
    format!("http://example.test/{:?}", started.elapsed())
}
