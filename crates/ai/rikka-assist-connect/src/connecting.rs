use std::cell::RefCell;
use std::time::Duration;

use rikka_app::prelude::*;
use rikka_assist::{McpHost, RegisterError, Registered, Registration};
use rikka_widgets::{column, row};

const WIDTH: f32 = 540.0;
const HEIGHT: f32 = 520.0;
const MIN_WIDTH: f32 = 400.0;
const MIN_HEIGHT: f32 = 320.0;
const COPIED_SHOWN: Duration = Duration::from_secs(2);

const STANDING: &str = "rikka-assist-connect.standing";
const COPY: &str = "rikka-assist-connect.copy";

thread_local! {
    static OPEN: RefCell<Option<Sender<Connecting>>> = const { RefCell::new(None) };
}

#[must_use]
pub fn label() -> Label {
    tr!("assist-connect.menu")
}

pub fn open(kit: &str, title: Label) {
    let shown = OPEN.with_borrow(|open| {
        open.as_ref()
            .filter(|sender| sender.is_alive())
            .map(Sender::window)
    });
    match shown {
        Some(window) => request_window(WindowRequest::Raise(window)),
        None => open_window(window(kit.to_owned(), title.to_string())),
    }
}

#[derive(State)]
struct Connecting {
    #[untracked]
    app: String,
    #[untracked]
    registration: Result<Registration, String>,
    hosts: Tracked<Vec<Host>>,
    copied: Tracked<bool>,
}

#[derive(Clone, Debug, PartialEq)]
struct Host {
    host: McpHost,
    standing: Standing,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Standing {
    Absent,
    Ready,
    Working,
    Configured,
    Added,
    Handed,
    Failed(String),
}

impl Connecting {
    fn new(kit: String, app: String, sender: Sender<Connecting>) -> Connecting {
        OPEN.with_borrow_mut(|open| *open = Some(sender));
        let registration = Registration::for_kit(&kit).map_err(|error| error.to_string());
        let hosts = McpHost::ALL
            .into_iter()
            .map(|host| Host {
                host,
                standing: match host.is_present() {
                    true => Standing::Ready,
                    false => Standing::Absent,
                },
            })
            .collect();
        Connecting {
            app,
            registration,
            hosts: Tracked::new(hosts),
            copied: Tracked::new(false),
        }
    }

    fn connect(&mut self, host: McpHost) {
        let Ok(registration) = self.registration.clone() else {
            return;
        };
        self.stand(host, Standing::Working);
        spawn_blocking(
            move || registration.register(host),
            move |connecting: &mut Connecting, outcome: Result<Registered, RegisterError>| {
                connecting.settle(host, outcome);
            },
        );
    }

    fn settle(&mut self, host: McpHost, outcome: Result<Registered, RegisterError>) {
        let standing = match outcome {
            Ok(Registered::Configured(_)) => Standing::Configured,
            Ok(Registered::Added) => Standing::Added,
            Ok(Registered::Handed) => Standing::Handed,
            Err(error) => {
                tracing::warn!(host = host.name(), %error, "failed to connect an AI app");
                Standing::Failed(error.to_string())
            }
        };
        motion::reshape();
        self.stand(host, standing);
    }

    fn stand(&mut self, host: McpHost, standing: Standing) {
        if let Some(entry) = self.hosts.iter_mut().find(|entry| entry.host == host) {
            entry.standing = standing;
        }
    }

    fn copy(&mut self) {
        if let Ok(registration) = &self.registration {
            set_text_of(Selection::Clipboard, &registration.snippet());
            self.copied.set(true);
            after_keyed(COPY, COPIED_SHOWN, |connecting: &mut Connecting| {
                connecting.copied.set(false);
            });
        }
    }
}

fn view(connecting: &Connecting) -> impl View {
    let app = connecting.app.as_str();
    let hosts: Vec<Element> = connecting
        .hosts
        .iter()
        .map(|host| row_of_host(host, app))
        .collect();
    let body = match &connecting.registration {
        Ok(registration) => vec![
            text(tr!("assist-connect.summary", app = app))
                .muted()
                .build(),
            section(
                tr!("assist-connect.hosts"),
                column_of(hosts).gap(Space::NORMAL).fill_width(),
            )
            .build(),
            section(
                tr!("assist-connect.manual"),
                manual(registration, *connecting.copied),
            )
            .build(),
        ],
        Err(reason) => vec![text(tr!("assist-connect.unfound", reason = reason.as_str())).build()],
    };
    page(body)
}

fn row_of_host(host: &Host, app: &str) -> Element {
    let named = host.host;
    let ready = !matches!(host.standing, Standing::Absent | Standing::Working);
    row! {
        column! {
            text(named.name()).bold();
            motion::swap(
                (STANDING, named, host.standing.clone()),
                text(standing_label(named, &host.standing, app)).caption().muted(),
            );
        }
        .gap(Space::TIGHT)
        .grow(1.0);
        button(tr!("assist-connect.connect"))
            .secondary()
            .small()
            .enabled(ready)
            .on_press(move |connecting: &mut Connecting| connecting.connect(named));
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .build()
}

fn manual(registration: &Registration, copied: bool) -> impl View {
    let copy_label = match copied {
        true => tr!("assist-connect.copied"),
        false => tr!("assist-connect.copy"),
    };
    column! {
        text(tr!("assist-connect.manual-summary")).caption().muted();
        text(registration.snippet()).caption();
        motion::swap(
            (COPY, copied),
            button(copy_label)
                .secondary()
                .small()
                .on_press(Connecting::copy),
        )
        .align_self(Align::Start);
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn standing_label(host: McpHost, standing: &Standing, app: &str) -> Label {
    match standing {
        Standing::Absent => tr!("assist-connect.absent"),
        Standing::Ready => match host {
            McpHost::ClaudeDesktop => tr!("assist-connect.ready.config"),
            McpHost::ClaudeCode => tr!("assist-connect.ready.command"),
            McpHost::VsCode | McpHost::GrokBuild => {
                tr!("assist-connect.ready.link", host = host.name())
            }
        },
        Standing::Working => tr!("assist-connect.working"),
        Standing::Configured => tr!("assist-connect.configured", host = host.name()),
        Standing::Added => tr!("assist-connect.added", host = host.name(), app = app),
        Standing::Handed => tr!("assist-connect.handed", host = host.name()),
        Standing::Failed(reason) => Label::from(reason.clone()),
    }
}

fn window(kit: String, app: String) -> Window<Connecting> {
    let title = tr!("assist-connect.title", app = app.as_str());
    Window::new(
        move |sender: Sender<Connecting>| Connecting::new(kit.clone(), app.clone(), sender),
        view,
    )
    .title(title)
    .size(WIDTH, HEIGHT)
    .min_size(MIN_WIDTH, MIN_HEIGHT)
}
