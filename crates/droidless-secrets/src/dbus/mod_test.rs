use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::thread;

use droidless_core::{Secret, SystemClock};
use zeroize::Zeroizing;

use super::wire::{FIXED, Header, Kind, Message, decode, encode, message_length};
use super::*;

/// One line the client wrote during authentication, its `\r\n` included.
fn read_line(stream: &mut UnixStream) -> String {
    let mut line = Vec::new();
    while !line.ends_with(b"\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        line.push(byte[0]);
    }
    String::from_utf8(line).unwrap()
}

/// A bus over `client` as user 1000, on the real clock, with five seconds for each call.
fn over(client: UnixStream) -> Result<Bus> {
    Bus::over(client, 1000, Arc::new(SystemClock), Duration::from_secs(5))
}

/// Both ends of a connection, each giving up after five seconds.
fn pair() -> (UnixStream, UnixStream) {
    let (client, peer) = UnixStream::pair().unwrap();
    for end in [&client, &peer] {
        end.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        end.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
    }
    (client, peer)
}

#[test]
fn session_is_a_config_error_when_the_bus_address_is_not_a_unix_socket() {
    // Arrange
    let addresses = ["tcp:host=x,port=1", "unixexec:path=/bin/x"];
    // Act
    let errors: Vec<String> = addresses
        .iter()
        .map(|address| {
            let env = Env::from_pairs([("DBUS_SESSION_BUS_ADDRESS", *address)]);
            Bus::session(&env, 1000, Arc::new(SystemClock), Duration::from_secs(1))
                .unwrap_err()
                .to_string()
        })
        .collect();
    // Assert
    assert_eq!(
        errors,
        [
            format!(
                "[config] droidless reaches the session bus over a unix socket only (tcp) — {BUS_FIX}"
            ),
            format!(
                "[config] droidless reaches the session bus over a unix socket only (unixexec) — {BUS_FIX}"
            ),
        ]
    );
}

#[test]
fn over_is_a_config_error_when_the_peer_rejects_the_authentication() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        let line = read_line(&mut peer);
        peer.write_all(b"REJECTED EXTERNAL\r\n").unwrap();
        line
    });
    // Act
    let error = over(client).unwrap_err().to_string();
    // Assert
    assert_eq!(peer.join().unwrap(), "\0AUTH EXTERNAL 31303030\r\n");
    assert_eq!(
        error,
        "[config] the D-Bus session bus refused droidless's credentials (REJECTED EXTERNAL) \
         — run droidless as the user who owns the desktop session"
    );
}

/// The peer's side: reads one whole message.
fn receive(peer: &mut UnixStream) -> Message {
    let mut fixed = [0; FIXED];
    peer.read_exact(&mut fixed).unwrap();
    let mut bytes = Zeroizing::new(vec![0; message_length(&fixed).unwrap()]);
    bytes[..FIXED].copy_from_slice(&fixed);
    peer.read_exact(&mut bytes[FIXED..]).unwrap();
    decode(bytes).unwrap()
}

fn send(peer: &mut UnixStream, header: &Header, body: &[Value]) {
    peer.write_all(&encode(header, body).unwrap()).unwrap();
}

/// A message from the peer, stamped with a sender as dbus-daemon stamps every message it routes.
fn from_peer(kind: Kind, serial: u32) -> Header {
    let mut header = Header::new(kind, serial);
    header.sender = Some(":1.3".into());
    header
}

/// A peer's message numbered `serial`, answering the client's `to`.
fn answer(kind: Kind, serial: u32, to: u32) -> Header {
    let mut header = from_peer(kind, serial);
    header.reply_serial = Some(to);
    header
}

fn signal(serial: u32, path: &str, interface: &str, member: &str) -> Header {
    let mut header = from_peer(Kind::Signal, serial);
    header.path = Some(path.into());
    header.interface = Some(interface.into());
    header.member = Some(member.into());
    header
}

/// Plays the bus through authentication and `Hello`, then announces the name it gave, as
/// dbus-daemon does. Returns the `Hello` call.
fn accept(peer: &mut UnixStream) -> Message {
    read_line(peer);
    peer.write_all(b"OK 0123456789abcdef0123456789abcdef\r\n")
        .unwrap();
    assert_eq!(read_line(peer), "BEGIN\r\n");
    let hello = receive(peer);
    let reply = answer(Kind::MethodReturn, 1, hello.header.serial);
    send(peer, &reply, &[Value::Str(":1.7".into())]);
    let acquired = signal(
        2,
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameAcquired",
    );
    send(peer, &acquired, &[Value::Str(":1.7".into())]);
    hello
}

fn read_alias() -> Call<'static> {
    Call {
        destination: "org.freedesktop.secrets",
        path: "/org/freedesktop/secrets",
        interface: "org.freedesktop.Secret.Service",
        member: "ReadAlias",
        body: vec![Value::Str("default".into())],
    }
}

#[test]
fn call_returns_the_reply_body_when_the_peer_answers_out_of_order() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        let hello = accept(&mut peer);
        let call = receive(&mut peer);
        let changed = signal(
            3,
            "/org/freedesktop/secrets",
            "org.freedesktop.Secret.Service",
            "CollectionChanged",
        );
        send(&mut peer, &changed, &[Value::Path("/c".into())]);
        let other = answer(Kind::MethodReturn, 4, call.header.serial + 1);
        send(&mut peer, &other, &[Value::Path("/wrong".into())]);
        let reply = answer(Kind::MethodReturn, 5, call.header.serial);
        let body = [
            Value::Path("/org/freedesktop/secrets/collection/login".into()),
            Value::Bytes(Secret::new(b"s3".to_vec())),
        ];
        send(&mut peer, &reply, &body);
        (hello, call.header.clone(), call.body().unwrap())
    });
    let mut bus = over(client).unwrap();
    // Act
    let reply = bus.call(&read_alias()).unwrap();
    // Assert
    let (hello, call, body) = peer.join().unwrap();
    assert_eq!(
        (
            hello.header.destination.as_deref(),
            hello.header.member.as_deref()
        ),
        (Some("org.freedesktop.DBus"), Some("Hello"))
    );
    assert_eq!(
        [call.destination, call.path, call.interface, call.member],
        [
            Some("org.freedesktop.secrets".into()),
            Some("/org/freedesktop/secrets".into()),
            Some("org.freedesktop.Secret.Service".into()),
            Some("ReadAlias".into()),
        ]
    );
    assert!(matches!(&body[..], [Value::Str(alias)] if alias == "default"));
    let [Value::Path(path), Value::Bytes(bytes)] = &reply[..] else {
        panic!("the reply is {reply:?}");
    };
    assert_eq!(path, "/org/freedesktop/secrets/collection/login");
    assert_eq!(bytes.expose(), b"s3");
}

#[test]
fn call_is_a_config_error_with_the_peers_text_when_it_answers_an_error() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        let call = receive(&mut peer);
        let mut error = answer(Kind::Error, 3, call.header.serial);
        error.error_name = Some("org.freedesktop.Secret.Error.NoSuchObject".into());
        send(
            &mut peer,
            &error,
            &[Value::Str("No such collection".into())],
        );
    });
    let mut bus = over(client).unwrap();
    // Act
    let error = bus.call(&read_alias()).unwrap_err();
    // Assert
    peer.join().unwrap();
    assert_eq!(
        error.to_string(),
        "[config] org.freedesktop.Secret.Error.NoSuchObject: No such collection \
         — check that the keyring is running and unlocked, then try again"
    );
}

const PROMPT: &str = "/org/freedesktop/secrets/prompt/p1";
const PROMPT_INTERFACE: &str = "org.freedesktop.Secret.Prompt";

fn completed(sender: &str) -> Match {
    Match {
        sender: sender.into(),
        path: PROMPT.into(),
        interface: PROMPT_INTERFACE.into(),
        member: "Completed".into(),
    }
}

/// A prompt's `Completed` signal from `sender`, whose result is the string `result`.
fn send_completed(peer: &mut UnixStream, serial: u32, sender: &str, result: &str) {
    let mut header = signal(serial, PROMPT, PROMPT_INTERFACE, "Completed");
    header.sender = Some(sender.into());
    let body = [
        Value::Bool(false),
        Value::Variant(Box::new(Value::Str(result.into()))),
    ];
    send(peer, &header, &body);
}

/// The peer's side of `subscribe`: answers `AddMatch` and returns its rule.
fn add_match(peer: &mut UnixStream, serial: u32) -> String {
    let call = receive(peer);
    assert_eq!(call.header.member.as_deref(), Some("AddMatch"));
    send(
        peer,
        &answer(Kind::MethodReturn, serial, call.header.serial),
        &[],
    );
    let [Value::Str(rule)] = &call.body().unwrap()[..] else {
        panic!("AddMatch without a rule")
    };
    rule.clone()
}

/// The string result of a `Completed` body.
fn result(body: &[Value]) -> String {
    match body {
        [Value::Bool(false), Value::Variant(inner)] => match &**inner {
            Value::Str(text) => text.clone(),
            other => format!("{other:?}"),
        },
        other => format!("{other:?}"),
    }
}

#[test]
fn wait_signal_returns_its_body_when_other_signals_come_first() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        let rule = add_match(&mut peer, 3);
        let noise = [
            Value::Bool(true),
            Value::Variant(Box::new(Value::Str(String::new()))),
        ];
        send(
            &mut peer,
            &signal(
                4,
                "/org/freedesktop/secrets/prompt/p0",
                PROMPT_INTERFACE,
                "Completed",
            ),
            &noise,
        );
        send(
            &mut peer,
            &signal(5, PROMPT, PROMPT_INTERFACE, "Other"),
            &noise,
        );
        send_completed(&mut peer, 6, ":1.3", "done");
        rule
    });
    let mut bus = over(client).unwrap();
    bus.subscribe(&completed(":1.3")).unwrap();
    // Act
    let body = bus
        .wait_signal(&completed(":1.3"), Duration::from_secs(5))
        .unwrap();
    // Assert
    assert_eq!(
        peer.join().unwrap(),
        "type='signal',sender=':1.3',path='/org/freedesktop/secrets/prompt/p1',\
         interface='org.freedesktop.Secret.Prompt',member='Completed'"
    );
    assert_eq!(result(&body), "done");
}

#[test]
fn wait_signal_returns_a_kept_signal_when_it_came_before_the_triggering_calls_reply() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        add_match(&mut peer, 3);
        let prompt = receive(&mut peer);
        send_completed(&mut peer, 4, ":1.3", "done");
        send(
            &mut peer,
            &answer(Kind::MethodReturn, 5, prompt.header.serial),
            &[],
        );
    });
    let mut bus = over(client).unwrap();
    bus.subscribe(&completed(":1.3")).unwrap();
    let prompt = Call {
        destination: "org.freedesktop.secrets",
        path: PROMPT,
        interface: PROMPT_INTERFACE,
        member: "Prompt",
        body: vec![Value::Str(String::new())],
    };
    bus.call(&prompt).unwrap();
    // The peer has closed: the signal can only come from what the call kept.
    peer.join().unwrap();
    // Act
    let body = bus
        .wait_signal(&completed(":1.3"), Duration::from_secs(5))
        .unwrap();
    // Assert
    assert_eq!(result(&body), "done");
}

#[test]
fn wait_signal_ignores_a_signal_from_another_sender_when_the_name_is_well_known() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        let owner = receive(&mut peer);
        send(
            &mut peer,
            &answer(Kind::MethodReturn, 3, owner.header.serial),
            &[Value::Str(":1.3".into())],
        );
        let rule = add_match(&mut peer, 4);
        send_completed(&mut peer, 5, ":1.9", "forged");
        send_completed(&mut peer, 6, ":1.3", "done");
        (owner.header.member.clone(), owner.body().unwrap(), rule)
    });
    let mut bus = over(client).unwrap();
    let secrets = completed("org.freedesktop.secrets");
    bus.subscribe(&secrets).unwrap();
    // Act
    let body = bus.wait_signal(&secrets, Duration::from_secs(5)).unwrap();
    // Assert
    let (member, name, rule) = peer.join().unwrap();
    assert_eq!(member.as_deref(), Some("GetNameOwner"));
    assert!(matches!(&name[..], [Value::Str(name)] if name == "org.freedesktop.secrets"));
    assert!(rule.contains("sender=':1.3'"), "{rule}");
    assert_eq!(result(&body), "done");
}

#[test]
fn wait_signal_returns_the_oldest_kept_when_more_than_64_signals_come_during_a_call() {
    // Arrange
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        add_match(&mut peer, 3);
        let call = receive(&mut peer);
        for n in 0..65 {
            send_completed(&mut peer, 4 + n, ":1.3", &n.to_string());
        }
        send(
            &mut peer,
            &answer(Kind::MethodReturn, 100, call.header.serial),
            &[],
        );
    });
    let mut bus = over(client).unwrap();
    bus.subscribe(&completed(":1.3")).unwrap();
    bus.call(&read_alias()).unwrap();
    peer.join().unwrap();
    // Act
    let first = bus
        .wait_signal(&completed(":1.3"), Duration::from_secs(5))
        .unwrap();
    let second = bus
        .wait_signal(&completed(":1.3"), Duration::from_secs(5))
        .unwrap();
    // Assert
    assert_eq!([result(&first), result(&second)], ["1", "2"]);
}

#[test]
fn session_is_a_config_error_naming_the_wait_when_the_bus_does_not_answer() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("bus");
    let listener = UnixListener::bind(&socket).unwrap();
    let silent = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut heard = Vec::new();
        stream.read_to_end(&mut heard).unwrap();
        heard
    });
    let address = format!("unix:path={},guid=0123", socket.display());
    let env = Env::from_pairs([("DBUS_SESSION_BUS_ADDRESS", address.as_str())]);
    // Act
    let error =
        Bus::session(&env, 1000, Arc::new(SystemClock), Duration::from_secs(1)).unwrap_err();
    // Assert
    assert!(silent.join().unwrap().starts_with(b"\0AUTH EXTERNAL "));
    assert_eq!(
        error.to_string(),
        "[config] the D-Bus peer did not answer in 1 s \
         — check that the keyring is running and answering, then try again"
    );
}

#[test]
fn session_is_a_config_error_when_no_bus_is_configured_or_listening() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().to_str().unwrap();
    let envs = [
        Env::from_pairs::<_, &str, &str>([]),
        Env::from_pairs([("DBUS_SESSION_BUS_ADDRESS", "")]),
        Env::from_pairs([("XDG_RUNTIME_DIR", runtime)]),
    ];
    // Act
    let errors: Vec<String> = envs
        .iter()
        .map(|env| {
            Bus::session(env, 1000, Arc::new(SystemClock), Duration::from_secs(1))
                .unwrap_err()
                .to_string()
        })
        .collect();
    // Assert
    let expected = format!("[config] no D-Bus session bus was found — {BUS_FIX}");
    assert_eq!(errors, [expected.clone(), expected.clone(), expected]);
}

#[cfg(target_os = "linux")]
#[test]
fn session_connects_and_says_hello_when_the_address_is_an_abstract_socket() {
    // Arrange
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::SocketAddr;
    let name = format!("droidless-test-{}", std::process::id());
    let listener =
        UnixListener::bind_addr(&SocketAddr::from_abstract_name(&name).unwrap()).unwrap();
    let bus = thread::spawn(move || {
        let (mut peer, _) = listener.accept().unwrap();
        accept(&mut peer).header.member
    });
    let address = format!("tcp:host=x,port=1;unix:abstract={name},guid=0123");
    let env = Env::from_pairs([("DBUS_SESSION_BUS_ADDRESS", address.as_str())]);
    // Act
    let session = Bus::session(&env, 1000, Arc::new(SystemClock), Duration::from_secs(5));
    // Assert
    assert!(session.is_ok(), "{session:?}");
    assert_eq!(bus.join().unwrap().as_deref(), Some("Hello"));
}

/// A client that authenticated, said `Hello` and sent one call; the peer then does `then`.
fn after_one_call(
    then: impl FnOnce(UnixStream, Message) + Send + 'static,
) -> (Bus, thread::JoinHandle<()>) {
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        let call = receive(&mut peer);
        then(peer, call);
    });
    (over(client).unwrap(), peer)
}

#[test]
fn call_is_a_config_error_with_a_fix_when_the_peer_closes_mid_message() {
    // Arrange
    let (mut bus, peer) = after_one_call(|mut peer, call| {
        let reply = encode(
            &answer(Kind::MethodReturn, 3, call.header.serial),
            &[Value::U32(1)],
        )
        .unwrap();
        peer.write_all(&reply[..FIXED]).unwrap();
    });
    // Act
    let error = bus.call(&read_alias()).unwrap_err();
    // Assert
    peer.join().unwrap();
    assert_eq!(
        error.to_string(),
        "[config] the D-Bus peer closed the connection — check that the keyring is running, then try again"
    );
}

/// The error `over` gives when the peer answers the authentication with `answer`.
fn authentication_error(answer: &'static [u8]) -> String {
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        read_line(&mut peer);
        peer.write_all(answer).unwrap();
    });
    let error = over(client).unwrap_err().to_string();
    peer.join().unwrap();
    error
}

#[test]
fn over_is_a_config_error_naming_the_answer_when_the_peer_answers_data_or_error() {
    // Arrange
    let answers: [&'static [u8]; 2] = [b"DATA\r\n", b"ERROR \"unknown command\"\r\n"];
    // Act
    let errors = answers.map(authentication_error);
    // Assert
    let fix = "check that DBUS_SESSION_BUS_ADDRESS names a D-Bus session bus";
    assert_eq!(
        errors,
        [
            format!(
                "[config] the D-Bus session bus gave an unexpected answer to the authentication (DATA) — {fix}"
            ),
            format!(
                "[config] the D-Bus session bus gave an unexpected answer to the authentication (ERROR \"unknown command\") — {fix}"
            ),
        ]
    );
}

#[test]
fn over_is_a_config_error_with_a_fix_when_the_authentication_answer_is_too_long() {
    // Arrange
    let answer: &'static [u8] = Box::leak(vec![b'O'; 600].into_boxed_slice());
    // Act
    let error = authentication_error(answer);
    // Assert
    assert_eq!(
        error,
        "[config] the D-Bus session bus answered the authentication with a line too long \
         — check that DBUS_SESSION_BUS_ADDRESS names a D-Bus session bus"
    );
}

#[test]
fn over_is_a_config_error_naming_milliseconds_when_the_timeout_is_under_a_second() {
    // Arrange
    let (client, mut peer) = pair();
    let silent = thread::spawn(move || {
        let mut heard = Vec::new();
        peer.read_to_end(&mut heard).unwrap();
    });
    // Act
    let error = Bus::over(
        client,
        1000,
        Arc::new(SystemClock),
        Duration::from_millis(250),
    )
    .unwrap_err();
    // Assert
    silent.join().unwrap();
    assert_eq!(
        error.to_string(),
        "[config] the D-Bus peer did not answer in 250 ms \
         — check that the keyring is running and answering, then try again"
    );
}

#[test]
fn call_is_a_config_error_on_time_when_the_peer_floods_other_messages() {
    // Arrange
    let clock = Arc::new(SystemClock);
    let (client, mut peer) = pair();
    let flood_clock = Arc::clone(&clock);
    let peer = thread::spawn(move || {
        accept(&mut peer);
        receive(&mut peer);
        let noise = encode(&signal(3, "/n", "org.example.Noise", "Tick"), &[]).unwrap();
        let until = flood_clock.monotonic() + Duration::from_secs(3);
        while flood_clock.monotonic() < until && peer.write_all(&noise).is_ok() {}
    });
    let mut bus = Bus::over(client, 1000, clock.clone(), Duration::from_millis(300)).unwrap();
    let started = clock.monotonic();
    // Act
    let error = bus.call(&read_alias()).unwrap_err();
    // Assert
    let took = clock.monotonic() - started;
    drop(bus);
    peer.join().unwrap();
    assert_eq!(
        error.to_string(),
        "[config] the D-Bus peer did not answer in 300 ms \
         — check that the keyring is running and answering, then try again"
    );
    assert!(took < Duration::from_secs(2), "the call took {took:?}");
}

#[test]
fn call_is_a_config_error_and_reads_nothing_when_an_earlier_read_failed_mid_frame() {
    // Arrange
    let (resume, resumed) = std::sync::mpsc::channel::<()>();
    let (client, mut peer) = pair();
    let peer = thread::spawn(move || {
        accept(&mut peer);
        let call = receive(&mut peer);
        let reply = encode(
            &answer(Kind::MethodReturn, 3, call.header.serial),
            &[Value::U32(1)],
        )
        .unwrap();
        peer.write_all(&reply[..FIXED]).unwrap();
        resumed.recv().unwrap();
        peer.write_all(&reply[FIXED..]).unwrap();
        peer
    });
    let mut bus = Bus::over(
        client,
        1000,
        Arc::new(SystemClock),
        Duration::from_millis(300),
    )
    .unwrap();
    let first = bus.call(&read_alias()).unwrap_err().to_string();
    resume.send(()).unwrap();
    let _peer = peer.join().unwrap();
    // Act
    let second = bus.call(&read_alias()).unwrap_err();
    // Assert
    assert!(
        first.starts_with("[config] the D-Bus peer did not answer in 300 ms"),
        "{first}"
    );
    assert_eq!(
        second.to_string(),
        "[config] the D-Bus connection is unusable after an earlier error \
         — open a new connection and try again"
    );
}
