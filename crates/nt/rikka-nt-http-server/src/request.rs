use std::net::{IpAddr, SocketAddr};

use rikka_nt_http::{Head, Method, request_header};
use rikka_nt_kernel::subsystem::Width;

use crate::exchange::Exchange;
use crate::fields::Writer;

const KNOWN_COUNT: usize = 41;

pub(crate) fn fixed_len(width: Width) -> usize {
    match width {
        Width::Narrow => 472,
        Width::Wide => 864,
    }
}

struct Tail {
    base: u64,
    bytes: Vec<u8>,
}

impl Tail {
    fn add(&mut self, bytes: &[u8], step: usize) -> u64 {
        self.bytes
            .resize(self.bytes.len().next_multiple_of(step), 0);
        let address = self.base + self.bytes.len() as u64;
        self.bytes.extend_from_slice(bytes);
        address
    }

    fn add_text(&mut self, text: &[u8]) -> u64 {
        let address = self.add(text, 1);
        self.bytes.push(0);
        address
    }
}

fn socket_address(address: SocketAddr) -> Vec<u8> {
    const INET: u16 = 2;
    const INET6: u16 = 23;
    let port = address.port().to_be_bytes();
    match address.ip().to_canonical() {
        IpAddr::V4(ip) => [&INET.to_le_bytes()[..], &port, &ip.octets(), &[0; 8]].concat(),
        IpAddr::V6(ip) => [
            &INET6.to_le_bytes()[..],
            &port,
            &[0; 4],
            &ip.octets(),
            &[0; 4],
        ]
        .concat(),
    }
}

fn joined(values: &[&[u8]], number: usize) -> Vec<u8> {
    const COOKIE: usize = 25;
    let separator: &[u8] = if number == COOKIE { b"; " } else { b", " };
    values.join(separator)
}

fn write_headers(to: &mut Writer, tail: &mut Tail, width: Width, head: &Head) {
    let mut known: [Vec<&[u8]>; KNOWN_COUNT] = std::array::from_fn(|_| Vec::new());
    let mut others = Writer::new(width);
    let mut other_count = 0;
    for header in &head.headers {
        if let Some(number) = request_header(&header.name) {
            known[number].push(&header.value);
            continue;
        }
        let name = tail.add_text(&header.name);
        let value = tail.add_text(&header.value);
        others.align_to_pointer();
        others.half(header.name.len() as u16);
        others.half(header.value.len() as u16);
        others.pointer(name);
        others.pointer(value);
        other_count += 1;
    }
    let others = if other_count == 0 {
        0
    } else {
        tail.add(&others.bytes, 8)
    };
    to.align_to_pointer();
    to.half(other_count);
    to.pointer(others);
    to.half(0);
    to.pointer(0);
    for (number, values) in known.iter().enumerate() {
        let value = (!values.is_empty()).then(|| joined(values, number));
        to.align_to_pointer();
        to.half(value.as_ref().map_or(0, |value| value.len() as u16));
        to.pointer(value.map_or(0, |value| tail.add_text(&value)));
    }
}

pub(crate) fn write(exchange: &Exchange, base: u64, width: Width) -> Vec<u8> {
    const HAS_BODY: u32 = 1;
    let arrival = &exchange.arrival;
    let (head, url) = (&arrival.head, &arrival.url);
    let fixed_len = fixed_len(width);
    let mut tail = Tail {
        base: base + fixed_len as u64,
        bytes: Vec::new(),
    };
    let scheme = "http://";
    let host = format!("{}:{}", url.host, url.port);
    let parts = [scheme, &host, &url.path, &url.query];
    let [scheme_len, host_len, path_len, query_len] =
        parts.map(|part| part.encode_utf16().count() * size_of::<u16>());
    let units = parts.into_iter().flat_map(str::encode_utf16).chain([0]);
    let full: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
    let full_len = full.len() - size_of::<u16>();
    let full = tail.add(&full, 8);
    let host_at = full + scheme_len as u64;
    let path_at = host_at + host_len as u64;
    let query_at = path_at + path_len as u64;
    let method = head.method();
    let unknown = (method == Method::UNKNOWN).then_some(&head.method);

    let mut to = Writer::new(width);
    to.word(if exchange.has_body() { HAS_BODY } else { 0 });
    to.long(exchange.connection.number);
    to.long(exchange.number);
    to.long(arrival.context);
    to.half(head.version.0);
    to.half(head.version.1);
    to.word(method.0);
    to.half(unknown.map_or(0, |name| name.len() as u16));
    to.half(head.target.len() as u16);
    to.pointer(unknown.map_or(0, |name| tail.add_text(name)));
    to.pointer(tail.add_text(&head.target));
    to.align_to_pointer();
    for len in [full_len, host_len, path_len, query_len] {
        to.half(len as u16);
    }
    for address in [full, host_at, path_at] {
        to.pointer(address);
    }
    to.pointer(if query_len == 0 { 0 } else { query_at });
    to.pointer(tail.add(&socket_address(exchange.connection.remote), 8));
    to.pointer(tail.add(&socket_address(exchange.connection.local), 8));
    write_headers(&mut to, &mut tail, width, head);
    to.long(arrival.head_len as u64);
    to.half(0);
    to.pointer(0);
    to.long(exchange.connection.number);
    to.pointer(0);
    to.align(8);
    to.half(0);
    to.pointer(0);
    to.align(8);
    debug_assert_eq!(to.bytes.len(), fixed_len);
    to.bytes.append(&mut tail.bytes);
    to.bytes
}
