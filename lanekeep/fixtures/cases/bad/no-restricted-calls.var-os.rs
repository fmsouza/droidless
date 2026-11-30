fn home() -> bool {
    std::env::var_os("HOME").is_some()
}
