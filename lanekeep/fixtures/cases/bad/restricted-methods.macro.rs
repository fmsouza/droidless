fn f(t: std::time::SystemTime, ui: &mut dyn Write) {
    println!("took {:?}", t.elapsed());
    assert!(t.elapsed().is_ok());
    let _ = writeln!(ui, "{}", t.elapsed().is_ok());
}
