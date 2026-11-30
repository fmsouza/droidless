fn go(dir: &std::path::Path) -> std::io::Result<()> {
    std::env::set_current_dir(dir)
}
