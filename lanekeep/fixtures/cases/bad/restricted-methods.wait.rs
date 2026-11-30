fn f(rx: Receiver<u8>, d: Duration) {
    let _ = rx.recv_timeout(d);
}
