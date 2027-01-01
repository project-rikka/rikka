use jiff::Timestamp;
use rikka_nt_http::{Answer, Head, Header};

const ENDING: &str = "Server: Microsoft-HTTPAPI/2.0\r\nDate: Fri, 01 Jan 2027 00:00:00 GMT\r\n";

fn written(request: &str, answer: &Answer) -> (String, bool) {
    let (head, _) = Head::parse(request.as_bytes()).unwrap().unwrap();
    let now: Timestamp = "2027-01-01T00:00:00Z".parse().unwrap();
    let written = answer.write(Some(&head), now);
    (
        String::from_utf8(written.bytes).unwrap(),
        written.disconnects,
    )
}

fn answer(status: u16, headers: &[(&str, &str)], len: Option<u64>) -> Answer {
    let headers = headers.iter().map(|(name, value)| Header {
        name: name.as_bytes().to_vec(),
        value: value.as_bytes().to_vec(),
    });
    Answer {
        status,
        reason: b"R".to_vec(),
        headers: headers.collect(),
        len,
        disconnects: false,
    }
}

#[test]
fn the_server_adds_what_programs_leave_out() {
    const GET: &str = "GET / HTTP/1.1\r\nHost: a\r\n\r\n";
    const HEAD: &str = "HEAD / HTTP/1.1\r\nHost: a\r\n\r\n";
    const OLD: &str = "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n";
    const LAST: &str = "GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n";
    let cases = [
        (
            GET,
            answer(200, &[], Some(5)),
            "Content-Length: 5\r\n{}",
            false,
        ),
        (GET, answer(200, &[], None), "{}Connection: close\r\n", true),
        (
            GET,
            answer(200, &[("Transfer-Encoding", "chunked")], None),
            "Transfer-Encoding: chunked\r\n{}",
            false,
        ),
        (
            GET,
            answer(200, &[("Connection", "close")], Some(0)),
            "Connection: close\r\nContent-Length: 0\r\n{}",
            true,
        ),
        (GET, answer(204, &[], Some(0)), "{}", false),
        (HEAD, answer(200, &[], None), "{}", false),
        (
            OLD,
            answer(200, &[], Some(1)),
            "Content-Length: 1\r\n{}Connection: keep-alive\r\n",
            false,
        ),
        (
            LAST,
            answer(200, &[], Some(1)),
            "Content-Length: 1\r\n{}Connection: close\r\n",
            true,
        ),
        (
            GET,
            answer(
                101,
                &[("Connection", "Upgrade"), ("Upgrade", "websocket")],
                None,
            ),
            "Connection: Upgrade\r\nUpgrade: websocket\r\n{}",
            false,
        ),
    ];
    for (request, answer, headers, disconnects) in cases {
        let headers = headers.replace("{}", ENDING);
        let wanted = format!("HTTP/1.1 {} R\r\n{headers}\r\n", answer.status);
        assert_eq!(written(request, &answer), (wanted, disconnects));
    }
}
