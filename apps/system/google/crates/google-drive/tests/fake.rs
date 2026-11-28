use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use google_drive::Drive;
use google_test_server::{Account, Request, Response};
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) files: BTreeMap<String, Stored>,
    sessions: BTreeMap<String, Session>,
    next: u64,
}

#[derive(Clone)]
pub(crate) struct Stored {
    pub(crate) meta: Value,
    pub(crate) content: Vec<u8>,
}

enum Session {
    Create(Value),
    Update(String, Value),
}

pub(crate) struct FakeDrive {
    pub(crate) state: Arc<Mutex<State>>,
    account: Account,
}

impl FakeDrive {
    pub(crate) fn start() -> FakeDrive {
        let state = Arc::new(Mutex::new(State::default()));
        let served = Arc::clone(&state);
        let account = Account::start(move |request| answer(&mut served.lock().unwrap(), request));
        FakeDrive { state, account }
    }

    pub(crate) async fn drive(&self) -> Drive {
        Drive::new(
            rikka_net::Client::new(),
            self.account.grants().await,
            &self.account.server.url("/drive/v3"),
            &self.account.server.url("/upload/drive/v3"),
        )
    }

    pub(crate) fn stored(&self) -> Vec<Stored> {
        self.state.lock().unwrap().files.values().cloned().collect()
    }

    pub(crate) fn put(&self, id: &str, name: &str, parent: &str, content: &[u8]) {
        self.put_meta(
            json!({
                "id": id,
                "name": name,
                "mimeType": "text/plain",
                "parents": [parent],
                "size": content.len().to_string(),
                "version": "1",
                "capabilities": { "canDelete": true, "canTrash": true },
            }),
            content,
        );
    }

    pub(crate) fn put_meta(&self, meta: Value, content: &[u8]) {
        let id = meta["id"].as_str().unwrap().to_owned();
        self.state.lock().unwrap().files.insert(
            id,
            Stored {
                meta,
                content: content.to_vec(),
            },
        );
    }

    pub(crate) fn asked(&self, path: &str) -> Vec<Request> {
        self.account.asked(path)
    }
}

fn answer(state: &mut State, request: &Request) -> Response {
    let path = request.path();
    let method = request.method.as_str();
    let query = request.query();
    let body = || serde_json::from_slice::<Value>(&request.body).unwrap_or(json!({}));
    match (method, path) {
        ("GET", "/drive/v3/files/generateIds") => {
            state.next += 1;
            json_answer(&json!({ "ids": [format!("generated-{}", state.next)] }))
        }
        ("POST", "/drive/v3/files") => {
            state.next += 1;
            let mut meta = body();
            if meta.get("id").is_none() {
                meta["id"] = json!(format!("folder-{}", state.next));
            }
            state.files.insert(
                meta["id"].as_str().unwrap().to_owned(),
                Stored {
                    meta: meta.clone(),
                    content: Vec::new(),
                },
            );
            json_answer(&meta)
        }
        ("POST", "/upload/drive/v3/files") => open(state, request, Session::Create(body())),
        ("PATCH", _) if path.starts_with("/upload/drive/v3/files/") => {
            let id = path
                .trim_start_matches("/upload/drive/v3/files/")
                .to_owned();
            open(state, request, Session::Update(id, body()))
        }
        ("PUT", _) if path.starts_with("/upload/session-") => {
            match state.sessions.remove(path.trim_start_matches("/upload/")) {
                Some(session) => store(state, session, request.body.clone()),
                None => Response::status(404),
            }
        }
        ("GET", "/drive/v3/files") => {
            let filter = query.get("q").cloned().unwrap_or_default();
            let files: Vec<Value> = state
                .files
                .values()
                .filter(|stored| matches(&stored.meta, &filter))
                .map(|stored| stored.meta.clone())
                .collect();
            json_answer(&json!({ "files": files }))
        }
        (_, _) if path.starts_with("/drive/v3/files/") => {
            let id = path.trim_start_matches("/drive/v3/files/");
            file_answer(state, method, id, request, &query, body())
        }
        _ => Response::status(400),
    }
}

fn open(state: &mut State, request: &Request, session: Session) -> Response {
    state.next += 1;
    let name = format!("session-{}", state.next);
    state.sessions.insert(name.clone(), session);
    let host = request.header("host").unwrap_or_default();
    Response::ok("").header("Location", &format!("http://{host}/upload/{name}"))
}

fn store(state: &mut State, session: Session, content: Vec<u8>) -> Response {
    let meta = match session {
        Session::Create(mut meta) => {
            state.next += 1;
            if meta.get("id").is_none() {
                meta["id"] = json!(format!("file-{}", state.next));
            }
            meta["version"] = json!("1");
            meta["capabilities"] = json!({ "canDelete": true, "canTrash": true });
            meta
        }
        Session::Update(id, change) => {
            let Some(stored) = state.files.get(&id) else {
                return Response::status(404);
            };
            let mut meta = stored.meta.clone();
            let version: u64 = meta["version"].as_str().unwrap_or("0").parse().unwrap();
            meta["version"] = json!((version + 1).to_string());
            if let Some(properties) = change.get("properties").and_then(Value::as_object) {
                for (key, value) in properties {
                    meta["properties"][key] = value.clone();
                }
            }
            meta
        }
    };
    let mut meta = meta;
    meta["size"] = json!(content.len().to_string());
    let id = meta["id"].as_str().unwrap().to_owned();
    state.files.insert(
        id,
        Stored {
            meta: meta.clone(),
            content,
        },
    );
    json_answer(&meta)
}

fn file_answer(
    state: &mut State,
    method: &str,
    id: &str,
    request: &Request,
    query: &std::collections::HashMap<String, String>,
    change: Value,
) -> Response {
    if method == "DELETE" {
        return match state.files.remove(id) {
            Some(_) => Response::status(204),
            None => Response::status(404),
        };
    }
    let Some(stored) = state.files.get_mut(id) else {
        return Response::status(404);
    };
    if method == "PATCH" {
        for (key, value) in change.as_object().into_iter().flatten() {
            stored.meta[key] = value.clone();
        }
        if let Some(added) = query.get("addParents") {
            stored.meta["parents"] = json!([added]);
        }
        return json_answer(&stored.meta);
    }
    if query.get("alt").map(String::as_str) != Some("media") {
        return json_answer(&stored.meta);
    }
    match request
        .header("range")
        .and_then(|range| range.strip_prefix("bytes="))
        .and_then(|range| range.split_once('-'))
    {
        Some((start, end)) => {
            let start: usize = start.parse().unwrap();
            let end: usize = end.parse::<usize>().unwrap().min(stored.content.len() - 1);
            Response::status(206).body(stored.content[start..=end].to_vec())
        }
        None => Response::ok(stored.content.clone()),
    }
}

fn matches(meta: &Value, filter: &str) -> bool {
    let properties = &meta["properties"];
    if filter.contains("properties has") {
        let locker = properties["rikkaLocker"].as_str().unwrap_or_default();
        return !locker.is_empty()
            && filter.contains(&format!("value='{locker}'"))
            && properties["rikkaLockerRole"] == "keyfile";
    }
    match filter.split_once("' in parents") {
        Some((parent, _)) => {
            meta["parents"].as_array().is_some_and(|parents| {
                parents
                    .iter()
                    .any(|each| each == parent.trim_start_matches('\''))
            }) && meta["trashed"] != true
        }
        None => false,
    }
}

fn json_answer(value: &Value) -> Response {
    Response::json(&value.to_string())
}
