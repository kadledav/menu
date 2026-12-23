//! Photos that come slowly or not at all, over real sockets.

use std::net::SocketAddr;
use std::time::Duration;

use jiff::tz::TimeZone;
use menu::config::Config;
use menu::server::{Limits, serve};
use menu::{http, store::Store};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, sleep, timeout};

const PASSWORD: &str = "testovaci heslo";
const STALL: Duration = Duration::from_millis(1000);
const REQUEST: Duration = Duration::from_millis(3000);
const JPEG: [u8; 3] = [0xff, 0xd8, 0xff];

async fn start() -> SocketAddr {
    let config = Config {
        listen: ([127, 0, 0, 1], 0).into(),
        database: "unused".into(),
        time_zone: TimeZone::UTC,
        password: PASSWORD.to_owned(),
        public_host: None,
    };
    let listener = TcpListener::bind(config.listen).await.expect("a port");
    let address = listener.local_addr().expect("an address");
    let limits = Limits {
        stall: STALL,
        request: REQUEST,
        ..Limits::default()
    };
    let store = Store::in_memory().expect("a database");
    let app = http::router(config, store);
    tokio::spawn(serve(listener, app, limits, std::future::pending()));
    address
}

async fn send(address: SocketAddr, request: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.expect("connected");
    stream.write_all(request.as_bytes()).await.expect("sent");
    stream
}

/// All that comes until the server closes the connection.
async fn answer(mut stream: TcpStream) -> String {
    let mut answer = Vec::new();
    let end = timeout(REQUEST * 3, stream.read_to_end(&mut answer)).await;
    assert!(end.is_ok(), "the connection stayed open");
    String::from_utf8_lossy(&answer).into_owned()
}

fn json(path: &str, cookie: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "POST {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\nCookie: {cookie}\r\n\
         Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
    )
}

#[tokio::test]
async fn stalled_uploads_make_way_for_a_slow_one() {
    let address = start().await;
    let login = format!(r#"{{"password":"{PASSWORD}"}}"#);
    let login = answer(send(address, &json("/api/login", "", &login)).await).await;
    let (_, cookie) = login.split_once("set-cookie: ").expect("logged in");
    let cookie = cookie.split(';').next().expect("a cookie");
    let meal = r#"{"name":"Buchty","servings":4,"kids_eat":true,"ingredients":"","steps":""}"#;
    let meal = answer(send(address, &json("/api/meals", cookie, meal)).await).await;
    assert!(meal.contains(r#""id":1"#), "{meal}");

    let upload = format!(
        "PUT /api/meals/1/photo?shown=none&thumb=3 HTTP/1.1\r\nHost: test\r\n\
         Connection: close\r\nCookie: {cookie}\r\nContent-Length: 30\r\n\r\n"
    );
    let begun = Instant::now();
    let mut stalled = Vec::new();
    for _ in 0..2 {
        let mut stream = send(address, &upload).await;
        stream.write_all(&JPEG).await.expect("sent");
        stalled.push(stream);
    }
    sleep(STALL / 5).await;

    // This one comes in small parts, all the time, and longer than a request
    // may take when the wait for the other two is counted in.
    let mut slow = send(address, &upload).await;
    let mut picture = [JPEG, JPEG].concat();
    picture.resize(30, 7);
    for part in picture.chunks(3) {
        sleep((REQUEST + STALL / 3) / 10).await;
        slow.write_all(part).await.expect("still open");
    }
    let saved = answer(slow).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    assert!(begun.elapsed() > REQUEST);
    for stream in stalled {
        assert_eq!(answer(stream).await, "");
    }
}
