use droidless_core::fs;
use std::path::Path;

fn f(p: &Path) {
    let _ = fs::read(p);
}
