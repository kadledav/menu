//! The limits on connections, over real sockets.

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::{Extension, Router};
use menu::server::{Limits, Peer, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

const HEALTH: &[u8] = b"GET /healthz HTTP/1.1\r\nHost: test\r\n\r\n";
const HALF_BODY: &[u8] = b"POST /echo HTTP/1.1\r\nHost: test\r\nContent-Length: 10\r\n\r\nhalf";
/// Longer than any test takes.
const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_millis(200);
/// More than the buffers of a socket hold.
const LARGE: usize = 30_000_000;

fn patient() -> Limits {
    Limits {
        connections: 8,
        head: LONG,
        request: LONG,
        stall: LONG,
        idle: LONG,
        shutdown: SHORT,
    }
}

struct Server {
    address: std::net::SocketAddr,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Server {
    async fn start(limits: Limits) -> Self {
        let app = Router::new()
            .route("/healthz", get(|| async { "ok" }))
            .route("/parts", get(|| async { in_parts() }))
            .route("/large", get(|| async { vec![b'x'; LARGE] }))
            .route(
                "/peer",
                get(|Extension(Peer(address)): Extension<Peer>| async move { address.to_string() }),
            )
            .route("/echo", post(|body: Bytes| async { body }))
            .layer(DefaultBodyLimit::max(1024));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(listener, app, limits, async {
            let _ = stopped.await;
        }));
        Self {
            address,
            stop,
            task,
        }
    }

    async fn connect(&self, sent: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(self.address).await.expect("connected");
        stream.write_all(sent).await.expect("sent");
        stream
    }

    async fn is_healthy(&self) -> bool {
        let mut stream = self.connect(HEALTH).await;
        answers(&mut stream).await
    }
}

/// Does a 200 come within a second?
async fn answers(stream: &mut TcpStream) -> bool {
    let mut answer = [0; 512];
    let read = timeout(Duration::from_secs(1), stream.read(&mut answer)).await;
    matches!(read, Ok(Ok(n)) if answer[..n].starts_with(b"HTTP/1.1 200"))
}

/// How long until the server closes the connection.
async fn closed_after(stream: &mut TcpStream) -> Duration {
    let start = Instant::now();
    let mut rest = Vec::new();
    let end = timeout(Duration::from_secs(5), stream.read_to_end(&mut rest)).await;
    assert!(end.is_ok(), "the connection stayed open");
    start.elapsed()
}

#[tokio::test]
async fn a_request_knows_where_it_came_from() {
    let server = Server::start(patient()).await;
    let ask = b"GET /peer HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n";
    let mut answer = String::new();
    let mut stream = server.connect(ask).await;
    stream.read_to_string(&mut answer).await.expect("an answer");
    assert!(answer.ends_with("\r\n\r\n127.0.0.1"), "{answer}");
}

#[tokio::test]
async fn unfinished_requests_and_silent_connections_end() {
    let server = Server::start(Limits {
        head: SHORT,
        request: SHORT * 3,
        ..patient()
    })
    .await;
    for (sent, limit) in [
        (&b""[..], SHORT),
        (b"GET /healthz HTT", SHORT),
        (HALF_BODY, SHORT * 3),
    ] {
        let mut stream = server.connect(sent).await;
        let took = closed_after(&mut stream).await;
        assert!(
            took >= limit - SHORT / 2 && took < limit + SHORT * 2,
            "{took:?}"
        );
    }
}

#[tokio::test]
async fn a_slow_drip_does_not_prolong_a_request() {
    let server = Server::start(Limits {
        head: SHORT,
        ..patient()
    })
    .await;
    let mut stream = server.connect(b"GET /healthz HTTP/1.1\r\nX: ").await;
    let start = Instant::now();
    while stream.write_all(b"a").await.is_ok() {
        assert!(start.elapsed() < Duration::from_secs(5), "still open");
        sleep(SHORT / 10).await;
    }
}

#[tokio::test]
async fn an_answered_connection_may_idle_longer_than_a_new_one() {
    let server = Server::start(Limits {
        head: SHORT,
        request: SHORT,
        idle: SHORT * 5,
        ..patient()
    })
    .await;
    let mut stream = server.connect(HEALTH).await;
    assert!(answers(&mut stream).await);
    sleep(SHORT * 2).await;
    stream.write_all(HEALTH).await.expect("still open");
    assert!(answers(&mut stream).await);
    assert!(closed_after(&mut stream).await >= SHORT * 4);
}

#[tokio::test]
async fn a_flood_keeps_nobody_out() {
    let server = Server::start(patient()).await;
    let mut flood = Vec::new();
    for sent in [&b""[..], b"GET / HT", HALF_BODY] {
        for _ in 0..50 {
            flood.push(server.connect(sent).await);
        }
        assert!(server.is_healthy().await);
    }
    // The first ones made room for the later ones.
    assert!(closed_after(&mut flood[0]).await < Duration::from_secs(1));
}

#[tokio::test]
async fn the_quietest_connection_makes_room() {
    let server = Server::start(patient()).await;
    let mut household = server.connect(HEALTH).await;
    assert!(answers(&mut household).await);
    for _ in 0..30 {
        server.connect(b"").await;
        household.write_all(HEALTH).await.expect("still open");
        assert!(answers(&mut household).await);
    }
}

#[tokio::test]
async fn stops_in_time_whatever_is_open() {
    let server = Server::start(patient()).await;
    let mut open = Vec::new();
    for sent in [&b""[..], b"GET / HT", HALF_BODY, HEALTH] {
        open.push(server.connect(sent).await);
    }
    assert!(server.is_healthy().await);
    server.stop.send(()).expect("running");
    let ended = timeout(SHORT * 5, server.task).await;
    assert!(matches!(ended, Ok(Ok(()))));
    for stream in &mut open {
        closed_after(stream).await;
    }
}

#[tokio::test]
async fn a_request_under_way_is_answered_before_the_end() {
    let server = Server::start(Limits {
        shutdown: LONG,
        ..patient()
    })
    .await;
    let mut stream = server.connect(HALF_BODY).await;
    assert!(server.is_healthy().await);
    server.stop.send(()).expect("running");
    sleep(SHORT / 2).await;
    stream.write_all(b" body.").await.expect("still open");
    assert!(answers(&mut stream).await);
    assert!(matches!(timeout(SHORT * 5, server.task).await, Ok(Ok(()))));
}

/// Four parts, each ready a while after the one before it.
fn in_parts() -> axum::body::Body {
    struct Parts(u8, std::pin::Pin<Box<tokio::time::Sleep>>);
    impl hyper::body::Body for Parts {
        type Data = Bytes;
        type Error = std::convert::Infallible;
        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, Self::Error>>> {
            if self.0 == 0 {
                return std::task::Poll::Ready(None);
            }
            std::task::ready!(self.1.as_mut().poll(cx));
            self.0 -= 1;
            self.1 = Box::pin(sleep(SHORT));
            let part = hyper::body::Frame::data(Bytes::from_static(b"part"));
            std::task::Poll::Ready(Some(Ok(part)))
        }
    }
    axum::body::Body::new(Parts(4, Box::pin(sleep(SHORT))))
}

#[tokio::test]
async fn an_answer_in_parts_may_take_longer_than_one_request() {
    let server = Server::start(Limits {
        request: SHORT * 2,
        ..patient()
    })
    .await;
    let mut stream = server
        .connect(b"GET /parts HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
        .await;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.expect("an answer");
    assert_eq!(answer.matches("part").count(), 4, "{answer}");
}

#[tokio::test]
async fn a_reader_that_stops_is_let_go() {
    let server = Server::start(Limits {
        request: SHORT,
        ..patient()
    })
    .await;
    // Nothing is read, so the answer fills the buffers and stays there.
    let mut stream = server
        .connect(b"GET /large HTTP/1.1\r\nHost: test\r\n\r\n")
        .await;
    sleep(SHORT * 5).await;
    let mut rest = Vec::new();
    let end = timeout(Duration::from_secs(5), stream.read_to_end(&mut rest)).await;
    assert!(end.is_ok(), "the connection stayed open");
    assert!(rest.len() < LARGE, "all was sent");
}
