use std::io;

fn warn() {
    let _ = writeln!(io::stderr(), "careful");
}
