fn url() -> String {
    format!("http://example.test/{}", std::env::var("X").unwrap_or_default())
}
