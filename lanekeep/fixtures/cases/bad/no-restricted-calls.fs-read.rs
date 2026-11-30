fn load() -> Vec<u8> {
    std::fs::read("key").unwrap_or_default()
}
