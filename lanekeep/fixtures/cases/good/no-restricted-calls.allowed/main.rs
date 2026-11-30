fn main() {
    let out = std::io::stdout();
    let err = std::io::stderr();
    let input = std::io::stdin();
    drop((out, err, input));
}
