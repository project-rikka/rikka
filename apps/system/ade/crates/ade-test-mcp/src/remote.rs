use rikka_sync::{Condvar, Mutex, MutexGuard};
use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::{Value, json};

use crate::asked::Asked;
use crate::guard::Guard;
use crate::reply::{Reply, event};

const ENDPOINT: &str = "/mcp";
const SESSION_ID: &str = "mcp-session-id";
const LAST_EVENT_ID: &str = "last-event-id";
const PROTOCOL_VERSION: &str = "mcp-protocol-version";
const MCP_METHOD: &str = "mcp-method";
const MCP_NAME: &str = "mcp-name";
const LEGACY_REVISION: &str = "2025-11-25";
const MODERN_REVISION: &str = "2026-07-28";
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const SUBSCRIPTION_KEY: &str = "io.modelcontextprotocol/subscriptionId";
const RECONNECTION_MILLISECONDS: u32 = 10;
const METHOD_NOT_FOUND: i64 = -32601;
const HEADER_MISMATCH: i64 = -32020;
const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answering {
    Json,
    Stream,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Era {
    Legacy,
    Modern,
}

#[derive(Clone)]
pub struct Remote {
    base: String,
    shared: Arc<Shared>,
}

struct Shared {
    base: String,
    answering: Answering,
    era: Era,
    state: Mutex<State>,
    arrived: Condvar,
}

struct Listener {
    subscription: Option<Value>,
    events: mpsc::Sender<String>,
}

#[derive(Default)]
struct State {
    asked: Vec<Asked>,
    guard: Option<Guard>,
    session: Option<String>,
    sessions: u32,
    tools: Vec<String>,
    listeners: Vec<Listener>,
    unheard: Vec<String>,
    held: HashMap<String, String>,
    events: u32,
}

impl Remote {
    #[must_use]
    pub fn start(answering: Answering) -> Remote {
        Remote::serving(answering, Era::Legacy, None)
    }

    #[must_use]
    pub fn modern() -> Remote {
        Remote::serving(Answering::Json, Era::Modern, None)
    }

    #[must_use]
    pub fn guarded() -> Remote {
        Remote::serving(Answering::Json, Era::Legacy, Some(Guard::default()))
    }

    fn serving(answering: Answering, era: Era, guard: Option<Guard>) -> Remote {
        let listener =
            TcpListener::bind("127.0.0.1:0").expect("test server should bind a free port");
        let base = format!(
            "http://{}",
            listener
                .local_addr()
                .expect("listener should have a local address")
        );
        let shared = Arc::new(Shared {
            base: base.clone(),
            answering,
            era,
            state: Mutex::new(State {
                guard,
                tools: vec![String::from("say")],
                ..State::default()
            }),
            arrived: Condvar::new(),
        });

        let serving = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    return;
                };
                let serving = Arc::clone(&serving);
                std::thread::spawn(move || serving.serve(stream));
            }
        });
        Remote { base, shared }
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{}{ENDPOINT}", self.base)
    }

    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        self.shared.state().asked.clone()
    }

    #[must_use]
    pub fn expect(&self, wanted: impl Fn(&Asked) -> bool) -> Asked {
        let (state, _) =
            self.shared
                .arrived
                .wait_timeout_while(self.shared.state(), TIMEOUT, |state| {
                    !state.asked.iter().any(&wanted)
                });
        state
            .asked
            .iter()
            .find(|asked| wanted(asked))
            .cloned()
            .expect("the awaited request should arrive")
    }

    pub fn offer(&self, tool: &str) {
        let mut state = self.shared.state();
        state.tools.push(tool.to_owned());
        let mut heard = false;
        let listeners = std::mem::take(&mut state.listeners);
        for listener in listeners {
            let mut changed = json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed",
            });
            if let Some(subscription) = &listener.subscription {
                changed["params"] = json!({ "_meta": { SUBSCRIPTION_KEY: subscription } });
            }
            let changed = state.event(&changed);
            if listener.events.send(changed).is_ok() {
                heard = true;
                state.listeners.push(listener);
            }
        }
        if !heard && self.shared.era == Era::Legacy {
            let changed = state.event(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed",
            }));
            state.unheard.push(changed);
        }
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock()
    }

    fn serve(&self, mut stream: TcpStream) {
        let Some(asked) = Asked::read(&stream) else {
            return;
        };
        let reply = self.reply(&asked);
        let _ = reply.write(&mut stream);
    }

    fn reply(&self, asked: &Asked) -> Reply {
        let mut state = self.state();
        state.asked.push(asked.clone());
        self.arrived.notify_all();

        if asked.path() != ENDPOINT {
            let page = state
                .guard
                .as_mut()
                .and_then(|guard| guard.page(&self.base, asked));
            return page.unwrap_or_else(|| Reply::status("404 Not Found"));
        }
        if state
            .guard
            .as_ref()
            .is_some_and(|guard| !guard.admits(asked))
        {
            return Guard::challenge(&self.base);
        }

        match (self.era, asked.method()) {
            (Era::Modern, "POST") => state.modern(asked),
            (Era::Modern, _) => Reply::status("405 Method Not Allowed"),
            (Era::Legacy, "POST") => self.posted(&mut state, asked),
            (Era::Legacy, "GET") if state.is_attached(asked) => state.listened(asked),
            (Era::Legacy, "DELETE") if state.is_attached(asked) => {
                state.session = None;
                state.listeners.clear();
                Reply::status("200 OK")
            }
            (Era::Legacy, "GET" | "DELETE") => Reply::status("404 Not Found"),
            (Era::Legacy, _) => Reply::status("405 Method Not Allowed"),
        }
    }

    fn posted(&self, state: &mut State, asked: &Asked) -> Reply {
        let Some(message) = asked.json() else {
            return Reply::status("400 Bad Request");
        };
        let method = message.get("method").and_then(Value::as_str);
        let id = message.get("id");

        if method == Some("initialize") {
            state.sessions += 1;
            let session = format!("session-{}", state.sessions);
            state.session = Some(session.clone());
            let greeting = answer(
                id,
                Ok(json!({
                    "protocolVersion": LEGACY_REVISION,
                    "capabilities": { "tools": { "listChanged": true } },
                    "serverInfo": { "name": "remote", "title": "Remote", "version": "1.0" },
                })),
            );
            return Reply::json("200 OK", greeting).with_header(SESSION_ID, session);
        }
        if !state.is_attached(asked) {
            return Reply::status("404 Not Found");
        }
        let (Some(method), Some(id)) = (method, id) else {
            return Reply::status("202 Accepted");
        };

        let answer = answer(Some(id), state.result(method, &message));
        match self.answering {
            Answering::Json => Reply::json("200 OK", answer),
            Answering::Stream => {
                let ping = json!({ "jsonrpc": "2.0", "id": "are-you-there", "method": "ping" });
                Reply::Events(vec![state.event(&ping), state.event(&answer)])
            }
            Answering::Interrupted if method == "tools/call" => {
                state.events += 1;
                let id = format!("event-{}", state.events);
                state.held.insert(id.clone(), event(&id, &answer));
                Reply::Events(vec![format!(
                    "retry: {RECONNECTION_MILLISECONDS}\nid: {id}\ndata:\n\n"
                )])
            }
            Answering::Interrupted => Reply::json("200 OK", answer),
        }
    }
}

impl State {
    fn is_attached(&self, asked: &Asked) -> bool {
        self.session.is_some() && asked.header(SESSION_ID) == self.session.as_deref()
    }

    fn event(&mut self, message: &Value) -> String {
        self.events += 1;
        event(&format!("event-{}", self.events), message)
    }

    fn listened(&mut self, asked: &Asked) -> Reply {
        let held = asked
            .header(LAST_EVENT_ID)
            .and_then(|last| self.held.remove(last));
        if let Some(held) = held {
            return Reply::Events(vec![held]);
        }

        let (listener, events) = mpsc::channel();
        for unheard in self.unheard.drain(..) {
            let _ = listener.send(unheard);
        }
        self.listeners.push(Listener {
            subscription: None,
            events: listener,
        });
        Reply::Listening(events)
    }

    fn modern(&mut self, asked: &Asked) -> Reply {
        let Some(message) = asked.json() else {
            return Reply::status("400 Bad Request");
        };
        let id = message.get("id").cloned();
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let declared = message["params"]["_meta"][VERSION_KEY].as_str();
        let named = message["params"]["name"].as_str();

        let mismatch = if asked.header(PROTOCOL_VERSION) != declared {
            Some("MCP-Protocol-Version differs from the body")
        } else if declared != Some(MODERN_REVISION) {
            Some("the request names no supported protocol version")
        } else if asked.header(MCP_METHOD) != Some(method) {
            Some("Mcp-Method differs from the body")
        } else if method == "tools/call" && asked.header(MCP_NAME) != named {
            Some("Mcp-Name differs from the body")
        } else {
            None
        };
        if let Some(mismatch) = mismatch {
            let refused = answer(
                id.as_ref(),
                Err(json!({ "code": HEADER_MISMATCH, "message": mismatch })),
            );
            return Reply::json("400 Bad Request", refused);
        }

        let complete = |mut result: Value| {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({
                "io.modelcontextprotocol/serverInfo": { "name": "remote", "title": "Remote", "version": "1.0" },
            });
            result
        };
        match method {
            "server/discover" => Reply::json(
                "200 OK",
                answer(
                    id.as_ref(),
                    Ok(complete(json!({
                        "supportedVersions": [MODERN_REVISION],
                        "capabilities": { "tools": { "listChanged": true } },
                        "ttlMs": 0,
                        "cacheScope": "public",
                    }))),
                ),
            ),
            "subscriptions/listen" => {
                let (listener, events) = mpsc::channel();
                let acknowledged = self.event(&json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/subscriptions/acknowledged",
                    "params": {
                        "_meta": { SUBSCRIPTION_KEY: id },
                        "notifications": { "toolsListChanged": true },
                    },
                }));
                let _ = listener.send(acknowledged);
                self.listeners.push(Listener {
                    subscription: id,
                    events: listener,
                });
                Reply::Listening(events)
            }
            "tools/list" | "tools/call" => match self.result(method, &message) {
                Ok(result) => Reply::json("200 OK", answer(id.as_ref(), Ok(complete(result)))),
                Err(error) => Reply::json("404 Not Found", answer(id.as_ref(), Err(error))),
            },
            unknown => Reply::json(
                "404 Not Found",
                answer(
                    id.as_ref(),
                    Err(json!({
                        "code": METHOD_NOT_FOUND,
                        "message": format!("method not found: {unknown}"),
                    })),
                ),
            ),
        }
    }

    fn result(&self, method: &str, message: &Value) -> Result<Value, Value> {
        match method {
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({
                "tools": self
                    .tools
                    .iter()
                    .map(|tool| json!({
                        "name": tool,
                        "description": format!("Does {tool}"),
                        "inputSchema": { "type": "object" },
                    }))
                    .collect::<Vec<Value>>(),
            })),
            "tools/call" => {
                let tool = message["params"]["name"].as_str().unwrap_or_default();
                Ok(json!({ "content": [{ "type": "text", "text": format!("{tool} done") }] }))
            }
            unknown => Err(json!({
                "code": METHOD_NOT_FOUND,
                "message": format!("method not found: {unknown}"),
            })),
        }
    }
}

fn answer(id: Option<&Value>, outcome: Result<Value, Value>) -> Value {
    match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    }
}

impl std::fmt::Debug for Remote {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Remote")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}
