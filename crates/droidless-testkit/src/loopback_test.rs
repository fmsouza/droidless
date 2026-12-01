use super::*;

fn exchange(server: &LoopbackServer, request: &str) -> String {
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn answers_500_nothing_scripted_when_the_queue_is_empty() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    // Act
    let answer = exchange(&server, "GET /x HTTP/1.1\r\nHost: a\r\n\r\n");
    // Assert
    assert!(answer.starts_with("HTTP/1.1 500 "));
    assert!(answer.ends_with("nothing scripted"));
}

#[test]
fn records_the_request_and_answers_with_the_queued_response_when_one_is_scripted() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(201, &[("X-Seen", "yes")], b"made");
    // Act
    let answer = exchange(
        &server,
        "POST /a?b=1 HTTP/1.1\r\nHost: a\r\nX-K: V\r\nContent-Length: 3\r\n\r\nabc",
    );
    // Assert
    assert!(answer.starts_with("HTTP/1.1 201 "));
    assert!(answer.contains("X-Seen: yes"));
    assert!(answer.ends_with("made"));
    let received = server.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].method, "POST");
    assert_eq!(received[0].target, "/a?b=1");
    assert_eq!(received[0].header("x-k"), Some("V"));
    assert_eq!(received[0].body, b"abc");
}

#[test]
fn refuses_connections_when_the_server_is_dropped() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let address = server.address;
    // Act
    drop(server);
    // Assert
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn closed_port_refuses_connections_when_servers_start_beside_it() {
    // Arrange
    let closed = ClosedPort::new().unwrap();
    // Act
    let servers: Vec<LoopbackServer> = (0..20).map(|_| LoopbackServer::start().unwrap()).collect();
    let connected = TcpStream::connect(closed.address);
    // Assert
    assert!(connected.is_err());
    assert!(
        servers
            .iter()
            .all(|server| server.address != closed.address)
    );
    assert_eq!(closed.endpoint(), format!("http://{}", closed.address));
}
