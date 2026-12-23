use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::StreamExt as _;
use rikka_sync::Mutex;
use rikka_tool::{Image, Reply};
use rikka_web::{
    DevtoolsEvent, Event, Load, MessageHandler, ScriptMessage, Session, SessionSettings,
    UserContent, UserScript, World,
};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, watch};

use crate::Told;
use crate::browser::Inner;
use crate::order::{Look, address, read_look, read_steps};
use crate::tab::{Tab, told};
use crate::{act, look};

const HANDLER: &str = "adeBrowser";
const PRELUDE: &str = include_str!("script.js");
const BLANK: &str = "<!doctype html><title>script</title>";
const START_PATIENCE: Duration = Duration::from_secs(20);
const LONGEST: usize = 30_000;

pub(crate) struct Control {
    session: Session,
    pictures: Arc<Mutex<Vec<Image>>>,
    stopped: watch::Sender<bool>,
}

struct Running<'c> {
    control: &'c Control,
    finished: bool,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.control.stop();
        }
    }
}

impl Control {
    async fn open(browser: &Arc<Inner>) -> Told<Arc<Control>> {
        let session = browser
            .engine
            .session(SessionSettings::new().private(true).background(true))?;
        session.set_user_content(
            UserContent::new()
                .handler(MessageHandler::new(HANDLER).with_replies())
                .script(UserScript::new("prelude", PRELUDE)),
        );
        let mut events = session
            .events()
            .ok_or_else(|| "the script page has no events".to_owned())?;
        session.load(Load::html(BLANK));
        let started = tokio::time::timeout(START_PATIENCE, async {
            while let Some(event) = events.next().await {
                if matches!(event, Event::PageStopped { .. }) {
                    return true;
                }
            }
            false
        })
        .await;
        if !matches!(started, Ok(true)) {
            return Err("the script page did not start".to_owned());
        }
        let pictures = Arc::new(Mutex::new(Vec::new()));
        let shown = Arc::clone(&pictures);
        let (stopped, stopping) = watch::channel(false);
        let asked = Arc::downgrade(browser);
        browser.engine.spawn(async move {
            while let Some(event) = events.next().await {
                match event {
                    Event::ScriptMessage(message) => {
                        serve(message, &asked, &shown, stopping.clone())
                    }
                    Event::NewSession(request) => request.deny(),
                    Event::Closed(_) => return,
                    _ => {}
                }
            }
        });
        Ok(Arc::new(Control {
            session,
            pictures,
            stopped,
        }))
    }

    fn stop(&self) {
        self.stopped.send_replace(true);
        self.session.close();
    }

    pub(crate) async fn run(browser: &Arc<Inner>, script: &str, patience: Duration) -> Told<Reply> {
        let control = {
            let mut kept = browser.control.lock().await;
            match kept.as_ref().filter(|control| control.session.is_open()) {
                Some(control) => Arc::clone(control),
                None => {
                    let opened = Control::open(browser).await?;
                    *kept = Some(Arc::clone(&opened));
                    opened
                }
            }
        };
        let mut running = Running {
            control: &control,
            finished: false,
        };
        let working = control
            .session
            .evaluate(format!("__run(async () => {{\n{script}\n}})"), &World::Page);
        let Ok(ran) = tokio::time::timeout(patience, working).await else {
            return Err(format!(
                "the script ran longer than {} s and was stopped; `state` starts empty again",
                patience.as_secs()
            ));
        };
        let ran = ran.map_err(told)?;
        running.finished = true;
        let pictures = std::mem::take(&mut *control.pictures.lock());
        let reply = pictures
            .into_iter()
            .fold(Reply::new(report(&ran)), Reply::image);
        Ok(match ran["failed"].is_string() {
            true => reply.failed(),
            false => reply,
        })
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stop();
    }
}

fn report(ran: &Value) -> String {
    let mut said: Vec<String> = ran["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str().map(str::to_owned))
        .collect();
    match (&ran["failed"], &ran["value"]) {
        (Value::String(error), _) => said.push(format!("failed: {error}")),
        (_, Value::Null) => {}
        (_, Value::String(text)) => said.push(text.clone()),
        (_, value) => said.push(value.to_string()),
    }
    let whole = match said.is_empty() {
        true => "done".to_owned(),
        false => said.join("\n"),
    };
    match whole.char_indices().nth(LONGEST) {
        Some((at, _)) => format!(
            "{}\n(cut at {LONGEST} characters; print less)",
            &whole[..at]
        ),
        None => whole,
    }
}

fn serve(
    message: ScriptMessage,
    browser: &Weak<Inner>,
    pictures: &Arc<Mutex<Vec<Image>>>,
    mut stopping: watch::Receiver<bool>,
) {
    let Some(reply) = message.reply else {
        return;
    };
    let Some(browser) = browser.upgrade() else {
        return reply.fail("the conversation has ended");
    };
    let engine = browser.engine.clone();
    let pictures = Arc::clone(pictures);
    let mut body = message.body;
    let args = body["args"].take();
    let op = body["op"].as_str().unwrap_or_default().to_owned();
    let heard = match op.as_str() {
        "next" => browser.tab(None).map(|tab| tab.heard.subscribe()),
        _ => None,
    };
    engine.spawn(async move {
        let answered = tokio::select! {
            answered = answer(&op, args, &browser, heard, &pictures) => answered,
            _ = stopping.wait_for(|stopped| *stopped) => return,
        };
        match answered {
            Ok(value) => reply.send(value),
            Err(reason) => reply.fail(reason),
        }
    });
}

async fn answer(
    op: &str,
    args: Value,
    browser: &Arc<Inner>,
    heard: Option<broadcast::Receiver<DevtoolsEvent>>,
    pictures: &Mutex<Vec<Image>>,
) -> Told<Value> {
    let tab = || browser.needed(None);
    match op {
        "cdp" => {
            let method = args["method"].as_str().unwrap_or_default();
            let params = args["params"].clone();
            let tab: Arc<Tab> = tab()?;
            match args["session"].as_str() {
                Some(session) => tab.call_in(session, method, params).await,
                None => tab.call(method, params).await,
            }
        }
        "next" => {
            tab()?.devtools().await?;
            let heard = heard.ok_or_else(|| "no page is open".to_owned())?;
            next(heard, &args).await
        }
        "page" => tab()?
            .session
            .evaluate(args["source"].as_str().unwrap_or_default(), &World::Page)
            .await
            .map_err(told),
        "open" => {
            let url = address(args["url"].as_str().unwrap_or_default())?;
            let opened = look::open(browser, &url, args["new_tab"] == true).await?;
            Ok(opened.text().into())
        }
        "look" => match read_look(args)? {
            Look::Picture { region } => {
                let (image, width, height) = look::capture(&tab()?, region).await?;
                pictures.lock().push(image);
                Ok(json!({ "width": width, "height": height }))
            }
            other => Ok(look::look(&tab()?, &other).await?.text().into()),
        },
        "act" => {
            let steps = read_steps(args["steps"].clone())?;
            act::perform(browser, &tab()?, steps).await?;
            Ok(Value::Null)
        }
        "tabs" => Ok(browser.listing().into()),
        "select" => {
            let id = args["tab"].as_u64();
            let tab = browser.needed(Some(id.ok_or("`selectTab` takes a tab number")?))?;
            browser.activate(tab.id);
            Ok(Value::Null)
        }
        other => Err(format!("\"{other}\" is no helper")),
    }
}

async fn next(mut heard: broadcast::Receiver<DevtoolsEvent>, args: &Value) -> Told<Value> {
    let method = args["method"].as_str().unwrap_or_default();
    let seconds = args["seconds"].as_f64().unwrap_or(0.0).clamp(0.0, 600.0);
    let waiting = async {
        loop {
            match heard.recv().await {
                Ok(event) if event.method == method => {
                    return Ok(json!({ "session": event.session, "params": event.params }));
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return Err("the page closed".to_owned()),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs_f64(seconds), waiting)
        .await
        .unwrap_or_else(|_| Err(format!("no {method} within {seconds} s")))
}
