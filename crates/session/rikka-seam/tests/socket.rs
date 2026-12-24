use std::collections::BTreeSet;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use rikka_seam::net::{SocketClient, SocketListener};
use rikka_seam::{
    Call, EventInfo, Manifest, Method, MethodInfo, Request, Service, ServiceContext, Version,
};
use rikka_test_property::{Property, Source, check};

struct Counter {
    seam: Option<ServiceContext>,
    total: i64,
}

impl Service for Counter {
    fn manifest(&self) -> Manifest {
        Manifest::new("example.counter", Version::new(1, 2))
            .summary("Counts")
            .method(MethodInfo::new("add"))
            .method(MethodInfo::new("total"))
            .event(EventInfo::new("changed"))
    }

    fn attach(&mut self, seam: ServiceContext) {
        self.seam = Some(seam);
    }

    fn call(&mut self, _: &mut (), method: Method, call: Call) {
        match &*method {
            "add" => {
                let by = match call.decode::<i64>() {
                    Ok(by) => by,
                    Err(error) => return call.fail(error),
                };
                self.total += by;
                if let Some(seam) = &self.seam {
                    let _ = seam.publisher().emit("changed", &self.total);
                }
                call.encode(&self.total);
            }
            "total" => call.encode(&self.total),
            _ => call.unknown_method(),
        }
    }
}

const MORE_THAN_A_FRAME: usize = (32 << 20) + 1;

struct Echo;

impl Service for Echo {
    fn manifest(&self) -> Manifest {
        Manifest::new("example.echo", Version::new(1, 0))
            .method(MethodInfo::new("echo"))
            .method(MethodInfo::new("flood"))
    }

    fn call(&mut self, _: &mut (), method: Method, call: Call) {
        match (&*method, call.decode::<serde_json::Value>()) {
            ("flood", Ok(_)) => call.encode(&"x".repeat(MORE_THAN_A_FRAME)),
            ("echo", Ok(value)) => call.encode(&value),
            ("echo", Err(error)) => call.fail(error),
            _ => call.unknown_method(),
        }
    }
}

#[derive(Default)]
struct Sink {
    calls: Vec<Call>,
}

impl Service for Sink {
    fn manifest(&self) -> Manifest {
        Manifest::new("example.sink", Version::new(1, 0)).method(MethodInfo::new("hold"))
    }

    fn call(&mut self, _: &mut (), method: Method, call: Call) {
        match &*method {
            "hold" => self.calls.push(call),
            _ => call.unknown_method(),
        }
    }
}

struct Host {
    _listener: SocketListener,
    path: PathBuf,
    _seam: rikka_test_seam::Host,
}

impl Host {
    fn start(directory: &tempfile::TempDir) -> Self {
        let path = directory.path().join("seam.sock");
        let seam = rikka_test_seam::Host::start(|seam| {
            seam.register(Counter {
                seam: None,
                total: 0,
            })
            .expect("counter should register");
            seam.register(Sink::default())
                .expect("sink should register");
            seam.register(Echo).expect("echo should register");
        });
        let listener = SocketListener::serve(&path, seam.client().clone())
            .expect("socket should bind in the temp dir");

        Self {
            _listener: listener,
            path,
            _seam: seam,
        }
    }
}

fn connect(host: &Host) -> SocketClient {
    SocketClient::connect(&host.path).expect("host should be listening")
}

fn json(source: &mut Source, depth: usize) -> serde_json::Value {
    use serde_json::Value;
    match source.below(if depth == 0 { 4 } else { 6 }) {
        0 => Value::Null,
        1 => Value::Bool(source.bool()),
        2 => Value::from(source.int::<i64>(..)),
        3 => Value::String(source.string(0..=24)),
        4 => Value::Array(source.vec(0..=4, |source| json(source, depth - 1))),
        _ => Value::Object(
            source
                .vec(0..=4, |source| {
                    (source.string(0..=8), json(source, depth - 1))
                })
                .into_iter()
                .collect(),
        ),
    }
}

fn echo(runtime: &tokio::runtime::Runtime, socket: &SocketClient, value: &serde_json::Value) {
    let reply = runtime
        .block_on(
            socket
                .client()
                .call(Request::new("example.echo", "echo").encode(value)),
        )
        .expect("echo should reply");
    assert_eq!(&reply.decode::<serde_json::Value>().unwrap(), value);
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn any_json_payload_round_trips_over_the_socket() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let runtime = runtime();
    let _entered = runtime.enter();
    let socket = connect(&host);
    check(
        |source| json(source, 3),
        |value| echo(&runtime, &socket, &value),
    );
}

#[test]
fn damaged_frames_from_one_peer_never_disturb_another() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let runtime = runtime();
    let _entered = runtime.enter();
    let socket = connect(&host);
    Property::new().cases(64).check(
        |source| {
            let call = format!(
                r#"{{"t":"call","id":{},"capability":"example.echo","method":"echo","payload":{}}}"#,
                source.int::<u32>(..),
                json(source, 2)
            );
            source.mutate(&framed(&call))
        },
        |bytes| {
            let mut stranger = UnixStream::connect(&host.path).expect("host should be listening");
            let _ = stranger.write_all(&bytes);
            drop(stranger);
            echo(&runtime, &socket, &serde_json::json!({"still": ["here"]}));
        },
    );
}

#[tokio::test]
async fn request_round_trips_over_socket() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let socket = connect(&host);
    let seam = socket.client();

    let reply = seam
        .call(rikka_seam::Request::new("example.counter", "add").encode(&7i64))
        .await
        .expect("counter should reply");
    assert_eq!(reply.decode::<i64>().unwrap(), 7);

    let total = seam
        .call(rikka_seam::Request::new("example.counter", "total"))
        .await
        .expect("counter should reply");
    assert_eq!(total.decode::<i64>().unwrap(), 7);
}

#[tokio::test]
async fn remote_event_is_delivered() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let socket = connect(&host);
    let seam = socket.client();
    let mut events = seam.subscribe();

    seam.notify(rikka_seam::Request::new("example.counter", "add").encode(&3i64));

    let delivery = events.next().await.expect("counter should announce");
    let event = delivery.event().expect("delivery should be an event");
    assert_eq!(event.capability().as_str(), "example.counter");
    assert_eq!(event.name(), "changed");
    assert_eq!(event.decode::<i64>().unwrap(), 3);
}

#[tokio::test]
async fn every_remote_subscriber_gets_each_event_once() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let sockets = [connect(&host), connect(&host)];
    let mut streams: Vec<_> = sockets
        .iter()
        .map(|socket| socket.client().subscribe())
        .collect();
    for socket in &sockets {
        socket
            .client()
            .call(Request::new("example.counter", "total"))
            .await
            .expect("each connection should be subscribed before it is answered");
    }
    let seam = sockets[0].client();

    for by in [3i64, 4] {
        seam.call(Request::new("example.counter", "add").encode(&by))
            .await
            .expect("counter should reply");
    }

    for events in &mut streams {
        let mut totals = Vec::new();
        while totals.len() < 2 {
            let delivery = events.next().await.expect("counter should announce");
            let event = delivery.event().expect("delivery should be an event");
            totals.push(event.decode::<i64>().unwrap());
        }
        assert_eq!(totals, [3, 7]);
    }
}

#[tokio::test]
async fn remote_error_keeps_code_and_message() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let socket = connect(&host);
    let seam = socket.client();

    let missing = seam
        .call(rikka_seam::Request::new("example.nothing", "add"))
        .await
        .unwrap_err();
    assert_eq!(missing.code(), 100, "routing band");
    assert!(missing.to_string().contains("example.nothing"));

    let too_new = seam
        .call(rikka_seam::Request::new("example.counter", "add").require(Version::new(2, 0)))
        .await
        .unwrap_err();
    assert_eq!(too_new.code(), 103);

    let wrong_shape = seam
        .call(rikka_seam::Request::new("example.counter", "add").encode("seven"))
        .await
        .unwrap_err();
    assert_eq!(wrong_shape.code(), 300, "payload band");
}

#[tokio::test]
async fn calls_fail_after_disconnect() {
    let directory = tempfile::tempdir().unwrap();
    let socket = {
        let host = Host::start(&directory);
        connect(&host)
    };

    socket.closed().await;
    assert!(!socket.is_connected());
    let error = socket
        .client()
        .call(rikka_seam::Request::new("example.counter", "total"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), 500, "transport band");
}

#[test]
fn disconnect_closes_event_queues() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let socket = connect(&host);
    let seam = socket.client();
    let mut events = seam.poll_events(None::<&str>);

    let (done, finished) = std::sync::mpsc::channel();
    let waiting = std::thread::spawn(move || {
        while events.blocking_next().is_some() {}
        let _ = done.send(());
    });

    drop(socket);

    finished
        .recv_timeout(Duration::from_secs(5))
        .expect("queue should end with its connection");
    waiting.join().expect("relay thread should end");
}

#[tokio::test]
async fn flooding_peer_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let socket = connect(&host);
    let seam = socket.client();

    let mut calls: FuturesUnordered<_> = (0..1024)
        .map(|_| Box::pin(seam.call(Request::new("example.sink", "hold"))))
        .collect();

    let first = tokio::time::timeout(Duration::from_secs(10), calls.next())
        .await
        .expect("flooding peer should be refused");

    assert!(
        matches!(&first, Some(Err(error)) if error.code() == 501),
        "asking past the connection's limit is answered with the overload code, not {first:?}"
    );
}

const STALL: Duration = Duration::from_secs(1);
const ANSWER_WAIT: Duration = Duration::from_secs(10);
const UNREAD_CALLS: usize = 100_000;
const HELD_CALLS: usize = 64;

fn framed(body: &str) -> Vec<u8> {
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(body.as_bytes());
    frame
}

fn read_frame(stream: &mut UnixStream) -> std::io::Result<serde_json::Value> {
    let mut header = [0u8; 4];
    stream.read_exact(&mut header)?;
    let mut body = vec![0u8; u32::from_le_bytes(header) as usize];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(std::io::Error::other)
}

#[test]
fn peer_that_never_reads_replies_is_throttled_and_answered_once_per_call() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let mut peer = UnixStream::connect(&host.path).expect("host should be listening");
    peer.set_write_timeout(Some(STALL)).unwrap();
    peer.set_read_timeout(Some(ANSWER_WAIT)).unwrap();

    let mut started = 0;
    let mut frame = Vec::new();
    let mut written = 0;
    while started < UNREAD_CALLS {
        if written == frame.len() {
            frame = framed(&format!(
                r#"{{"t":"call","id":{started},"capability":"example.sink","method":"hold","payload":null}}"#
            ));
            written = 0;
            started += 1;
        }
        match peer.write(&frame[written..]) {
            Ok(count) => written += count,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                break;
            }
            Err(error) => panic!("failed to write a call: {error}"),
        }
    }
    assert!(
        started < UNREAD_CALLS,
        "the host kept reading {started} calls while none of its replies were read"
    );

    let rest = frame[written..].to_vec();
    let mut finishing = peer.try_clone().unwrap();
    finishing.set_write_timeout(None).unwrap();
    let finisher = std::thread::spawn(move || finishing.write_all(&rest));

    let mut refused = BTreeSet::new();
    while refused.len() < started - HELD_CALLS {
        let frame = read_frame(&mut peer).expect("every refused call should be answered");
        assert_eq!(frame["code"], 501, "{frame}");
        let id = frame["id"].as_u64().unwrap() as usize;
        assert!(id >= HELD_CALLS, "held call {id} was refused");
        assert!(refused.insert(id), "call {id} was answered twice");
    }
    finisher
        .join()
        .unwrap()
        .expect("the last call should be written");
}

#[test]
fn peer_subscribing_without_end_is_disconnected() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);
    let mut peer = UnixStream::connect(&host.path).expect("host should be listening");
    peer.set_read_timeout(Some(ANSWER_WAIT)).unwrap();
    let subscribe = framed(r#"{"t":"subscribe"}"#);
    for _ in 0..1000 {
        if peer.write_all(&subscribe).is_err() {
            break;
        }
    }
    let mut answer = [0u8; 64];
    let read = peer.read(&mut answer);
    assert!(
        match &read {
            Ok(count) => *count == 0,
            Err(error) => !matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
        },
        "the host hangs up on a peer that subscribes without end: {read:?}"
    );
}

#[tokio::test]
async fn oversized_frame_closes_only_that_peer() {
    let directory = tempfile::tempdir().unwrap();
    let host = Host::start(&directory);

    let mut stranger = UnixStream::connect(&host.path).expect("host should be listening");
    stranger
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("socket timeout should be set");
    stranger
        .write_all(&u32::MAX.to_le_bytes())
        .expect("header should be sent");
    let _ = stranger.write_all(b"not read");
    let mut answer = [0u8; 64];
    let read = stranger.read(&mut answer);
    assert!(
        match &read {
            Ok(count) => *count == 0,
            Err(error) => !matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
        },
        "the host hangs up rather than answering a frame it never read: {read:?}"
    );

    let total = connect(&host)
        .client()
        .call(Request::new("example.counter", "total"))
        .await
        .expect("counter should still reply");
    assert_eq!(total.decode::<i64>().unwrap(), 0);
}

#[test]
fn too_large_messages_fail_alone() {
    let directory = tempfile::tempdir().expect("a folder");
    let host = Host::start(&directory);
    let connection = connect(&host);
    let client = connection.client();

    let held = client.call(Request::new("example.sink", "hold"));
    let large = Request::new("example.echo", "echo").encode(&"x".repeat(MORE_THAN_A_FRAME));
    for refused in [large, Request::new("example.echo", "flood")] {
        let error = client
            .call(refused)
            .blocking_wait()
            .expect_err("the message is too large");
        assert!(error.to_string().contains("too large"), "{error}");
    }

    let total: i64 = client
        .call(Request::new("example.counter", "total"))
        .blocking_wait()
        .and_then(|reply| reply.decode())
        .expect("the connection survives");
    assert_eq!(total, 0);
    assert!(connection.is_connected());
    drop(held);
}
