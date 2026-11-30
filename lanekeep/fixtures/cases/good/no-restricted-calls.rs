use std::io::Write;

fn report(out: &mut dyn Write) {
    let _ = writeln!(out, "done");
}
