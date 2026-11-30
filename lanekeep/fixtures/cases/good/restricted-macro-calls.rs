use std::io::Write;

fn report(out: &mut dyn Write, err: &mut dyn Write) {
    // writeln!(std::io::stdout(), ..) is what this replaces.
    let _ = writeln!(out, "call std::io::stdout() {}", "x");
    let _ = writeln!(err, "{}", out.flush().is_ok());
}
