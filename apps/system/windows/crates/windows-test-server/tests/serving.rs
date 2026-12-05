use std::io::{Read, Write};
use std::net::TcpStream;

use windows_test_server::{Response, Server};

fn exchange(server: &Server, method: &str, path: &str, headers: &[(&str, &str)]) -> String {
    let address = server.url("/").socket_addrs(|| None).expect("address")[0];
    let mut stream = TcpStream::connect(address).expect("connects");
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: test\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .expect("request is sent");
    let mut reply = String::new();
    stream.read_to_string(&mut reply).expect("reply is read");
    reply
}

#[test]
fn unknown_paths_are_not_found_and_still_counted() {
    let server = Server::start();
    let reply = exchange(&server, "GET", "/missing", &[]);
    assert!(reply.starts_with("HTTP/1.1 404 "), "{reply}");
    assert_eq!(server.hits("/missing"), 1);
    assert_eq!(server.hits("/other"), 0);
}

#[test]
fn served_responses_carry_status_headers_and_body() {
    let server = Server::start();
    server.serve(
        "/page",
        Response::ok("hello").with_header("Link", "<next>; rel=\"next\""),
    );
    let reply = exchange(&server, "GET", "/page", &[]);
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    assert!(reply.contains("Content-Length: 5\r\n"), "{reply}");
    assert!(reply.contains("Link: <next>; rel=\"next\"\r\n"), "{reply}");
    assert!(reply.ends_with("\r\n\r\nhello"), "{reply}");
}

#[test]
fn head_requests_get_no_body() {
    let server = Server::start();
    server.serve("/page", Response::ok("hello"));
    let reply = exchange(&server, "HEAD", "/page", &[]);
    assert!(reply.contains("Content-Length: 5\r\n"), "{reply}");
    assert!(reply.ends_with("\r\n\r\n"), "{reply}");
}

#[test]
fn serving_a_path_again_replaces_it() {
    let server = Server::start();
    server.serve("/page", Response::ok("first"));
    server.serve("/page", Response::status(500));
    let reply = exchange(&server, "GET", "/page", &[]);
    assert!(reply.starts_with("HTTP/1.1 500 "), "{reply}");
}

#[test]
fn tagged_bodies_are_revalidated_and_requests_keep_their_headers() {
    let server = Server::start();
    server.serve_tagged("/data", "body", "\"v1\"");
    let fresh = exchange(&server, "GET", "/data", &[]);
    assert!(fresh.starts_with("HTTP/1.1 200 "), "{fresh}");
    assert!(fresh.contains("ETag: \"v1\"\r\n"), "{fresh}");
    let revalidated = exchange(&server, "GET", "/data", &[("If-None-Match", "\"v1\"")]);
    assert!(revalidated.starts_with("HTTP/1.1 304 "), "{revalidated}");
    let changed = exchange(&server, "GET", "/data", &[("If-None-Match", "\"v0\"")]);
    assert!(changed.starts_with("HTTP/1.1 200 "), "{changed}");
    let requests = server.requests("/data");
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].header("if-none-match"), None);
    assert_eq!(requests[1].header("IF-NONE-MATCH"), Some("\"v1\""));
}
