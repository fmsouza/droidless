fn f(d: Duration) {
    std::thread::park_timeout(d);
}
