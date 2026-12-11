use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use axum::extract::{ConnectInfo, Request};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::{Limits, serve};

const SHORT: Duration = Duration::from_millis(300);
const PATIENCE: Duration = Duration::from_secs(5);

struct Server {
    addr: SocketAddr,
    stop: oneshot::Sender<()>,
    done: JoinHandle<()>,
}

async fn start(header_read_timeout: Duration, max_connections: usize) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/ip", get(client_address))
        .route("/slow", get(slow))
        .route("/echo", get(echo_after_upgrade))
        .into_make_service_with_connect_info::<SocketAddr>();
    let limits = Limits {
        header_read_timeout,
        max_connections,
    };
    let (stop, stopped) = oneshot::channel::<()>();
    let done = tokio::spawn(serve(listener, app, limits, async {
        let _ = stopped.await;
    }));
    Server { addr, stop, done }
}

async fn client_address(ConnectInfo(peer): ConnectInfo<SocketAddr>) -> String {
    peer.to_string()
}

async fn slow() -> &'static str {
    tokio::time::sleep(SHORT).await;
    "done"
}

async fn echo_after_upgrade(mut request: Request) -> Response {
    let upgrade = hyper::upgrade::on(&mut request);
    tokio::spawn(async move {
        let Ok(upgraded) = upgrade.await else { return };
        let mut io = TokioIo::new(upgraded);
        let mut received = [0; 5];
        if io.read_exact(&mut received).await.is_ok() {
            let _ = io.write_all(&received).await;
        }
    });
    let headers = [(header::CONNECTION, "upgrade"), (header::UPGRADE, "echo")];
    (StatusCode::SWITCHING_PROTOCOLS, headers).into_response()
}

fn get_request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
}

async fn connect(server: &Server) -> TcpStream {
    TcpStream::connect(server.addr).await.unwrap()
}

async fn read_until_closed(stream: &mut TcpStream) -> Option<String> {
    let mut received = Vec::new();
    let finished = timeout(PATIENCE, stream.read_to_end(&mut received)).await;
    finished
        .is_ok()
        .then(|| String::from_utf8_lossy(&received).into_owned())
}

const H2_PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
const H2_DATA: u8 = 0;
const H2_HEADERS: u8 = 1;
const H2_SETTINGS: u8 = 4;
const H2_END_STREAM: u8 = 1;
const H2_END_HEADERS: u8 = 4;

fn h2_frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(payload.len()).unwrap().to_be_bytes();
    let mut frame = vec![length[1], length[2], length[3], kind, flags];
    frame.extend_from_slice(&stream.to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

fn h2_greeting() -> Vec<u8> {
    [H2_PREFACE, &h2_frame(H2_SETTINGS, 0, 0, &[])].concat()
}

async fn read_h2_frame(stream: &mut TcpStream) -> (u8, u8, u32, Vec<u8>) {
    let mut head = [0; 9];
    stream.read_exact(&mut head).await.unwrap();
    let length = u32::from_be_bytes([0, head[0], head[1], head[2]]);
    let stream_id = u32::from_be_bytes([head[5], head[6], head[7], head[8]]) & 0x7fff_ffff;
    let mut payload = vec![0; usize::try_from(length).unwrap()];
    stream.read_exact(&mut payload).await.unwrap();
    (head[3], head[4], stream_id, payload)
}

async fn read_h2_body(stream: &mut TcpStream, stream_id: u32) -> String {
    let mut body = Vec::new();
    loop {
        let (kind, flags, id, payload) = read_h2_frame(stream).await;
        if kind == H2_DATA && id == stream_id {
            body.extend(payload);
            if flags & H2_END_STREAM != 0 {
                return String::from_utf8(body).unwrap();
            }
        }
    }
}

async fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).await.unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

#[tokio::test]
async fn a_request_head_that_arrives_too_slowly_is_cut_off() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;

    stream
        .write_all(b"GET /ip HTTP/1.1\r\nHost: test\r\n")
        .await
        .unwrap();
    let reply = read_until_closed(&mut stream).await;

    let reply = reply.expect("the server kept a half-sent request head open");
    assert!(!reply.contains("200 OK"), "{reply}");
}

#[tokio::test]
async fn a_connection_that_sends_nothing_is_cut_off() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;

    let reply = read_until_closed(&mut stream).await;

    assert_eq!(reply.as_deref(), Some(""));
}

#[tokio::test]
async fn a_request_in_time_is_answered_with_the_client_address() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;
    let client = stream.local_addr().unwrap();

    stream
        .write_all(get_request("/ip").as_bytes())
        .await
        .unwrap();
    let reply = read_until_closed(&mut stream).await.unwrap();

    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
    assert!(reply.ends_with(&client.to_string()), "{reply}");
}

#[tokio::test]
async fn an_http2_request_is_answered_with_the_client_address() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;
    let client = stream.local_addr().unwrap();
    let get_ip = [
        &[0x82, 0x86, 0x44, 0x03][..],
        b"/ip",
        &[0x41, 0x04],
        b"test",
    ]
    .concat();
    let flags = H2_END_STREAM | H2_END_HEADERS;

    let request = [h2_greeting(), h2_frame(H2_HEADERS, flags, 1, &get_ip)].concat();
    stream.write_all(&request).await.unwrap();
    let body = timeout(PATIENCE, read_h2_body(&mut stream, 1)).await;

    assert_eq!(body.unwrap(), client.to_string());
}

#[tokio::test]
async fn an_http2_connection_that_sends_no_request_is_cut_off() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;

    stream.write_all(&h2_greeting()).await.unwrap();
    let reply = read_until_closed(&mut stream).await;

    assert!(
        reply.is_some(),
        "the server kept an idle HTTP/2 connection open"
    );
}

#[tokio::test]
async fn an_upgraded_connection_outlives_the_header_timeout() {
    let server = start(SHORT, 10).await;
    let mut stream = connect(&server).await;

    let upgrade =
        "GET /echo HTTP/1.1\r\nHost: test\r\nConnection: upgrade\r\nUpgrade: echo\r\n\r\n";
    stream.write_all(upgrade.as_bytes()).await.unwrap();
    let head = read_head(&mut stream).await;
    tokio::time::sleep(SHORT * 2).await;
    stream.write_all(b"hello").await.unwrap();
    let mut echoed = [0; 5];
    stream.read_exact(&mut echoed).await.unwrap();

    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    assert_eq!(&echoed, b"hello");
}

#[tokio::test]
async fn at_the_cap_a_new_connection_waits_for_an_open_one_to_close() {
    let server = start(PATIENCE * 2, 1).await;
    let holder = connect(&server).await;
    let mut waiting = connect(&server).await;
    waiting
        .write_all(get_request("/ip").as_bytes())
        .await
        .unwrap();

    let mut first_byte = [0; 1];
    let while_full = timeout(SHORT, waiting.read(&mut first_byte)).await;
    drop(holder);
    let reply = read_until_closed(&mut waiting).await.unwrap();

    assert!(while_full.is_err(), "answered while at the cap");
    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
}

#[tokio::test]
async fn stopping_lets_a_request_in_progress_finish_and_stops_accepting() {
    let server = start(PATIENCE, 10).await;
    let mut stream = connect(&server).await;
    stream
        .write_all(get_request("/slow").as_bytes())
        .await
        .unwrap();
    tokio::time::sleep(SHORT / 3).await;

    server.stop.send(()).unwrap();
    let reply = read_until_closed(&mut stream).await.unwrap();
    let stopped = timeout(PATIENCE, server.done).await;

    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
    assert!(reply.ends_with("done"), "{reply}");
    assert!(stopped.is_ok(), "serve kept running after the stop");
    assert!(TcpStream::connect(server.addr).await.is_err());
}

#[tokio::test]
async fn an_upgraded_connection_leaves_the_count() {
    let server = start(PATIENCE * 2, 1).await;
    let mut upgraded = connect(&server).await;
    let upgrade =
        "GET /echo HTTP/1.1\r\nHost: test\r\nConnection: upgrade\r\nUpgrade: echo\r\n\r\n";
    upgraded.write_all(upgrade.as_bytes()).await.unwrap();
    let head = read_head(&mut upgraded).await;

    let mut next = connect(&server).await;
    next.write_all(get_request("/ip").as_bytes()).await.unwrap();
    let reply = read_until_closed(&mut next).await;
    upgraded.write_all(b"hello").await.unwrap();
    let mut echoed = [0; 5];
    upgraded.read_exact(&mut echoed).await.unwrap();

    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    let reply = reply.expect("a new connection waited while only an upgraded one was open");
    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
    assert_eq!(&echoed, b"hello");
}

#[test]
fn the_deploy_guide_and_rules_quote_the_limits() {
    let seconds = super::LIMITS.header_read_timeout.as_secs();
    let cap = super::LIMITS.max_connections;
    let guide = include_str!("../../../docs/deploy.md");
    assert!(guide.contains(&format!("idle for {seconds} seconds")));
    assert!(guide.contains(&format!("under {seconds} seconds")));
    assert!(guide.contains(&format!("at most {cap} at once")));
    let rules = include_str!("../../../.claude/rules/server.md");
    assert!(rules.contains(&format!("at most {cap} open")));
    assert!(rules.contains(&format!("gets {seconds} s to send its first request")));
    assert!(rules.contains(&format!("gets {seconds} s too")));
}
