fn f<'a>(x: &'a str) -> String {
    let _ = run!(r##"a "# std::env::var("X") "##);
    let _ = run!('"', "std::env::var");
    let _ = run!(g::<'a>(x), "std::env::var", 'c');
    format!("x")
}
