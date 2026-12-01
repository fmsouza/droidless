fn missing(e: std::env::VarError) -> bool {
    matches!(e, std::env::VarError::NotPresent)
}
