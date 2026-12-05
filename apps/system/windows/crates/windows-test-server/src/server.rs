use std::collections::HashMap;
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use rikka_net::Url;

use crate::request::Request;
use crate::response::Response;

type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

#[derive(Default)]
struct State {
    routes: Mutex<HashMap<String, Handler>>,
    requests: Mutex<Vec<Request>>,
}

pub struct Server {
    origin: String,
    state: Arc<State>,
}

impl fmt::Debug for Server {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Server")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let origin = format!("http://{}", listener.local_addr().expect("bound address"));
        let state = Arc::new(State::default());
        let shared = Arc::clone(&state);
        thread::Builder::new()
            .name("windows-test-server".to_owned())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let state = Arc::clone(&shared);
                    thread::spawn(move || handle(stream, &state));
                }
            })
            .expect("server thread starts");
        Server { origin, state }
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn url(&self, path: &str) -> Url {
        Url::parse(&format!("{}{path}", self.origin)).expect("valid test URL")
    }

    pub fn serve(&self, path: &str, response: Response) {
        self.serve_with(path, move |_| response.clone());
    }

    pub fn serve_with(
        &self,
        path: &str,
        handler: impl Fn(&Request) -> Response + Send + Sync + 'static,
    ) {
        self.state
            .routes
            .lock()
            .expect("routes lock")
            .insert(path.to_owned(), Arc::new(handler));
    }

    pub fn serve_tagged(&self, path: &str, body: impl Into<Vec<u8>>, etag: &str) {
        let (body, etag) = (body.into(), etag.to_owned());
        self.serve_with(path, move |request| {
            if request.header("if-none-match") == Some(etag.as_str()) {
                Response::status(304)
            } else {
                Response::ok(body.clone()).with_header("ETag", &etag)
            }
        });
    }

    pub fn requests(&self, path: &str) -> Vec<Request> {
        self.state
            .requests
            .lock()
            .expect("requests lock")
            .iter()
            .filter(|request| request.path == path)
            .cloned()
            .collect()
    }

    pub fn hits(&self, path: &str) -> usize {
        self.requests(path).len()
    }
}

fn handle(stream: TcpStream, state: &State) {
    let mut reader = BufReader::new(stream);
    let Some(request) = read_request(&mut reader) else {
        return;
    };
    state
        .requests
        .lock()
        .expect("requests lock")
        .push(request.clone());
    let handler = state
        .routes
        .lock()
        .expect("routes lock")
        .get(&request.path)
        .cloned();
    let response = handler.map_or_else(Response::not_found, |handler| handler(&request));
    let mut stream = reader.into_inner();
    let _ = stream.write_all(response.head().as_bytes());
    if request.method != "HEAD" {
        let _ = stream.write_all(&response.body);
    }
    let _ = stream.flush();
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut start = String::new();
    reader.read_line(&mut start).ok()?;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) if line == "\r\n" => break,
            Ok(_) => {
                if let Some((name, value)) = line.split_once(':') {
                    headers.push((name.trim().to_owned(), value.trim().to_owned()));
                }
            }
        }
    }
    let mut parts = start.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    Some(Request::new(method, path, headers))
}
