fn f() {
    let _ = run!(r##"a "# b"##, std::env::var("X"));
}
