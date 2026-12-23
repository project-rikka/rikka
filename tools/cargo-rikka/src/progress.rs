use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CLEAR: &str = "\x1b[2K\r";
const SHOWN: usize = 3;
const REDRAWN_EVERY: Duration = Duration::from_millis(80);
const WIDTH: usize = 100;

#[derive(Debug)]
pub(crate) struct Progress {
    state: Option<Mutex<State>>,
}

#[derive(Debug)]
struct State {
    running: BTreeMap<String, Instant>,
    done: usize,
    drawn: Instant,
}

impl Progress {
    pub(crate) fn new() -> Self {
        Self {
            state: std::io::stderr().is_terminal().then(|| {
                Mutex::new(State {
                    running: BTreeMap::new(),
                    done: 0,
                    drawn: Instant::now(),
                })
            }),
        }
    }

    pub(crate) fn start(&self, label: &str) {
        self.change(|state| {
            state.running.insert(label.to_owned(), Instant::now());
        });
    }

    pub(crate) fn end(&self, label: &str) {
        self.change(|state| {
            state.running.remove(label);
            state.done += 1;
        });
    }

    pub(crate) fn print(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.state {
            Some(_) => eprint!("{CLEAR}{text}"),
            None => eprint!("{text}"),
        }
    }

    pub(crate) fn finish(&self) {
        if self.state.is_some() {
            eprint!("{CLEAR}");
        }
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let Some(state) = &self.state else {
            return;
        };
        let mut state = state.lock().expect("no holder of the progress lock panics");
        change(&mut state);
        if state.drawn.elapsed() < REDRAWN_EVERY {
            return;
        }
        state.drawn = Instant::now();
        let mut oldest: Vec<(&Instant, &String)> = state
            .running
            .iter()
            .map(|(label, started)| (started, label))
            .collect();
        oldest.sort();
        let names: Vec<&str> = oldest
            .iter()
            .take(SHOWN)
            .map(|(_, label)| label.as_str())
            .collect();
        let line: String = format!(
            "{} done, {} running: {}",
            state.done,
            state.running.len(),
            names.join(", ")
        )
        .chars()
        .take(WIDTH)
        .collect();
        let mut terminal = std::io::stderr().lock();
        let _ = write!(terminal, "{CLEAR}{line}");
        let _ = terminal.flush();
    }
}
