fn f<'a>(x: &'a str) -> String {
    format!("x{}", run!(g::<'a>(x), "s", std::env::var("X")))
}
