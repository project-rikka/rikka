use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use rikka::{
    Activation, Align, App, ButtonVariant, Context, DurationStyle, MessageArgs, RunningApp,
    SPACE_LOOSE, SPACE_ROOMY, SPACE_SNUG, Settings, TextRole, View, WakeKind, WakeLock,
    WindowBuilder,
};

const MANIFEST: &str = r##"
id = "org.rikka.examples.focus_timer"
name = { default = "Focus Timer", ja = "集中タイマー" }
summary = { default = "Count down a focus session", ja = "集中する時間を計る" }
icon = "timer"
color = "#c2410c"
categories = ["Utility"]

[[settings]]
key = "minutes"
default = 25
summary = { default = "Length of a session in minutes", ja = "1 回の長さ (分)" }
minimum = 1
maximum = 120

[[actions]]
id = "start"
name = { default = "Start a session", ja = "集中を始める" }
icon = "play_arrow"
"##;

const ENGLISH: &str = r#"
title = "Focus Timer"
start = "Start"
pause = "Pause"
reset = "Reset"
length = "{minutes, plural, one {# minute} other {# minutes}}"
finished = "Finished at {when, time, short}"
reason = "A focus session is running"
"#;

const JAPANESE: &str = r#"
title = "集中タイマー"
start = "開始"
pause = "一時停止"
reset = "リセット"
length = "{minutes, plural, other {# 分}}"
finished = "{when, time, short} に終了"
reason = "集中タイマーが動いています"
"#;

const MINUTES: &str = "minutes";
const TICK: &str = "tick";
const TICK_MILLISECONDS: u32 = 250;
const SHORTEST: i64 = 1;
const LONGEST: i64 = 120;

struct Timer {
    settings: Settings,
    deadline: Option<Instant>,
    remaining: Duration,
    finished_at: Option<i64>,
    wake: Option<WakeLock>,
    start_when_shown: bool,
}

type Shared = Arc<Mutex<Timer>>;

impl Timer {
    fn length(&self) -> Duration {
        let minutes = u64::try_from(self.settings.get_int(MINUTES)).unwrap_or(1);
        Duration::from_secs(minutes * 60)
    }

    fn left(&self) -> Duration {
        match self.deadline {
            Some(deadline) => deadline.saturating_duration_since(Instant::now()),
            None => self.remaining,
        }
    }

    fn is_running(&self) -> bool {
        self.deadline.is_some()
    }
}

fn lock(timer: &Shared) -> MutexGuard<'_, Timer> {
    timer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn start(timer: &Shared, context: &Context) {
    {
        let mut state = lock(timer);
        if state.is_running() {
            return;
        }
        state.deadline = Some(Instant::now() + state.remaining);
        state.finished_at = None;
        state.wake = Some(WakeLock::new(WakeKind::Display, rikka::tr("reason")));
    }
    let ticking = Arc::clone(timer);
    context.every(TICK, TICK_MILLISECONDS, move |context| {
        tick(&ticking, context)
    });
}

fn pause(timer: &Shared, context: &Context) {
    let mut state = lock(timer);
    state.remaining = state.left();
    state.deadline = None;
    state.wake = None;
    context.cancel(TICK);
}

fn tick(timer: &Shared, context: &Context) {
    if !lock(timer).left().is_zero() {
        return;
    }
    pause(timer, context);
    let mut state = lock(timer);
    state.remaining = state.length();
    state.finished_at = Some(unix_milliseconds());
}

fn change_length(timer: &Shared, minutes: i64) {
    let mut state = lock(timer);
    if state.settings.set_int(MINUTES, minutes).is_ok() && !state.is_running() {
        state.remaining = state.length();
    }
}

fn view(view: &mut View, timer: &Shared) {
    let state = lock(timer);
    let running = state.is_running();
    let minutes = state.settings.get_int(MINUTES);
    let adjustable = !running && !state.settings.is_locked(MINUTES);
    let left = u64::try_from(state.left().as_millis()).unwrap_or(u64::MAX);
    view.column(|view| {
        view.text(rikka::format_duration(left, DurationStyle::Digital))
            .text_style(TextRole::Display);
        view.row(|view| {
            let toggled = Arc::clone(timer);
            view.button(rikka::tr(if running { "pause" } else { "start" }))
                .on_press(move |context| match lock(&toggled).is_running() {
                    true => pause(&toggled, context),
                    false => start(&toggled, context),
                });
            let reset = Arc::clone(timer);
            view.button(rikka::tr("reset"))
                .button_style(ButtonVariant::Secondary)
                .enabled(!running && state.remaining != state.length())
                .on_press(move |_| {
                    let mut state = lock(&reset);
                    state.remaining = state.length();
                });
        })
        .gap(SPACE_SNUG);
        view.row(|view| {
            let shorter = Arc::clone(timer);
            view.button("−")
                .button_style(ButtonVariant::Secondary)
                .enabled(adjustable && minutes > SHORTEST)
                .on_press(move |_| change_length(&shorter, minutes - 1));
            let length = MessageArgs::new().int("minutes", minutes);
            view.text(rikka::tr_with("length", &length));
            let longer = Arc::clone(timer);
            view.button("+")
                .button_style(ButtonVariant::Secondary)
                .enabled(adjustable && minutes < LONGEST)
                .on_press(move |_| change_length(&longer, minutes + 1));
        })
        .gap(SPACE_SNUG)
        .align_items(Align::Center);
        if let Some(when) = state.finished_at {
            let finished = MessageArgs::new().int("when", when);
            view.text(rikka::tr_with("finished", &finished))
                .text_style(TextRole::Caption);
        }
    })
    .gap(SPACE_ROOMY)
    .padding(SPACE_LOOSE);
}

fn activate(app: &mut RunningApp, activation: &mut Activation, timer: &Shared) {
    let wanted = activation.action() == "start";
    if app.window_count() == 0 {
        lock(timer).start_when_shown = wanted;
        return;
    }
    let window = app.window(0);
    window.present();
    if wanted {
        let starting = Arc::clone(timer);
        if window
            .post(move |context| start(&starting, context))
            .is_err()
        {
            lock(timer).start_when_shown = true;
        }
    }
}

fn unix_milliseconds() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

fn main() -> ExitCode {
    let app = App::from_manifest(MANIFEST)
        .add_catalog("en.toml", ENGLISH)
        .add_catalog("ja.toml", JAPANESE);
    let settings = app.settings();
    let timer: Shared = Arc::new(Mutex::new(Timer {
        settings: settings.clone(),
        deadline: None,
        remaining: Duration::ZERO,
        finished_at: None,
        wake: None,
        start_when_shown: false,
    }));
    {
        let mut state = lock(&timer);
        state.remaining = state.length();
    }

    let followed = Arc::clone(&timer);
    settings.on_change(move |key| {
        let mut state = lock(&followed);
        if key == MINUTES && !state.is_running() {
            state.remaining = state.length();
        }
    });

    let shown = Arc::clone(&timer);
    let opened = Arc::clone(&timer);
    let window = WindowBuilder::new(move |into| view(into, &shown))
        .title(rikka::tr("title"))
        .size(360.0, 280.0)
        .on_start(move |context| {
            let wanted = std::mem::take(&mut lock(&opened).start_when_shown);
            if wanted {
                start(&opened, context);
            }
        });
    let activated = Arc::clone(&timer);
    match app
        .add_window(window)
        .on_activate(move |app, activation| activate(app, activation, &activated))
        .run()
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("focus_timer: {error}");
            ExitCode::FAILURE
        }
    }
}
