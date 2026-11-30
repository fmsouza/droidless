use std::path::PathBuf;

fn home() -> Option<PathBuf> {
    std::env::home_dir()
}
