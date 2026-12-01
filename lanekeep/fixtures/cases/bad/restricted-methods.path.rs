fn probe(path: &std::path::Path, dir: &std::path::Path) {
    let _ = path.exists();
    let _ = path.metadata();
    let _ = dir.read_dir();
}
