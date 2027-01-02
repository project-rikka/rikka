use rikka_nt_http::{Chunks, Fault, Framing, Head, Method, request_header, response_header};

fn parsed(text: &str) -> Head {
    Head::parse(text.as_bytes()).unwrap().unwrap().0
}

#[test]
fn heads_end_at_their_empty_line() {
    let text = b"\r\nPOST /a?b HTTP/1.1\r\nHost: x\r\nX-Two:  words here \r\n\r\nbody";
    let (head, len) = Head::parse(text).unwrap().unwrap();
    assert_eq!(&text[len..], b"body");
    assert_eq!(head.method(), Method(6));
    assert_eq!(head.target, b"/a?b");
    assert_eq!(head.values("x-two").collect::<Vec<_>>(), [b"words here"]);
    assert_eq!(Head::parse(&text[..len - 1]), Ok(None));
}

#[test]
fn what_is_no_request_is_refused() {
    let long = format!("GET / HTTP/1.1\r\nHost: {}", "x".repeat(70_000));
    let cases = [
        ("GET /\r\n\r\n", Fault::Malformed),
        ("GET / HTTP/1.1\r\n\r\n", Fault::Malformed),
        (
            "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",
            Fault::Malformed,
        ),
        ("GET / HTTP/1.1\r\nHost : a\r\n\r\n", Fault::Malformed),
        (
            "GET / HTTP/1.1\r\nHost: a\r\n folded\r\n\r\n",
            Fault::Malformed,
        ),
        ("GET / HTTP/3.0\r\nHost: a\r\n\r\n", Fault::UnknownVersion),
        (&long, Fault::TooLong),
    ];
    for (text, fault) in cases {
        let text_start = &text[..text.len().min(40)];
        assert_eq!(Head::parse(text.as_bytes()), Err(fault), "{text_start:?}");
    }
}

#[test]
fn bodies_end_in_one_way_only() {
    let cases = [
        ("", Ok(Framing::Empty)),
        ("Content-Length: 0\r\n", Ok(Framing::Empty)),
        ("Content-Length: 12\r\n", Ok(Framing::Sized(12))),
        ("Transfer-Encoding: chunked\r\n", Ok(Framing::Chunked)),
        ("Transfer-Encoding: gzip\r\n", Err(Fault::UnknownEncoding)),
        ("Content-Length: +1\r\n", Err(Fault::Malformed)),
        (
            "Content-Length: 1\r\nContent-Length: 2\r\n",
            Err(Fault::Malformed),
        ),
        (
            "Content-Length: 1\r\nTransfer-Encoding: chunked\r\n",
            Err(Fault::Malformed),
        ),
    ];
    for (headers, framing) in cases {
        let head = parsed(&format!("POST / HTTP/1.1\r\nHost: a\r\n{headers}\r\n"));
        assert_eq!(head.framing(), framing, "{headers:?}");
    }
}

#[test]
fn connections_last_as_the_version_says() {
    let cases = [
        ("HTTP/1.1", "", true),
        ("HTTP/1.1", "Connection: Upgrade, Close\r\n", false),
        ("HTTP/1.0", "", false),
        ("HTTP/1.0", "Connection: Keep-Alive\r\n", true),
    ];
    for (version, headers, stays) in cases {
        let head = parsed(&format!("GET / {version}\r\nHost: a\r\n{headers}\r\n"));
        assert_eq!(head.stays_connected(), stays, "{version} {headers:?}");
    }
}

#[test]
fn chunks_come_together_however_they_arrive() {
    let text = b"4;name=value\r\nwiki\r\n10\r\n0123456789abcdef\r\n0\r\nTrailer: x\r\n\r\nnext";
    for step in [1, 3, 7, text.len()] {
        let (mut chunks, mut body) = (Chunks::default(), Vec::new());
        let (mut pending, mut left) = (Vec::new(), text.as_slice());
        while !chunks.are_over() {
            let (now, later) = left.split_at(step.min(left.len()));
            pending.extend_from_slice(now);
            left = later;
            let len = chunks.take(&pending, &mut body).unwrap();
            pending.drain(..len);
        }
        pending.extend_from_slice(left);
        assert_eq!(body, b"wiki0123456789abcdef", "{step} at once");
        assert_eq!(pending, b"next", "{step} at once");
    }
    for broken in ["x\r\n", "\r\n", "1\r\nab\r\n"] {
        let taken = Chunks::default().take(broken.as_bytes(), &mut Vec::new());
        assert_eq!(taken, Err(Fault::Malformed), "{broken:?}");
    }
}

#[test]
fn headers_have_the_numbers_of_windows() {
    let of_requests = [
        ("cache-control", Some(0)),
        ("Last-Modified", Some(19)),
        ("Accept", Some(20)),
        ("Host", Some(28)),
        ("User-Agent", Some(40)),
        ("Server", None),
    ];
    for (name, number) in of_requests {
        assert_eq!(request_header(name.as_bytes()), number, "{name}");
    }
    let of_responses = [
        (20, Some("Accept-Ranges")),
        (27, Some("Set-Cookie")),
        (29, Some("WWW-Authenticate")),
        (30, None),
    ];
    for (number, name) in of_responses {
        assert_eq!(response_header(number), name);
    }
}
