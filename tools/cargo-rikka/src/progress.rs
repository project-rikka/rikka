use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CLEAR: &str = "\x1b[2K\r";
const SHOWN: usize = 3;
const REDRAWN_EVERY: Duration = Duration::from_millis(80);
const WIDTH: usize = 100;
const REPORTED_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(crate) struct Progress {
    state: Mutex<State>,
    terminal: bool,
}

#[derive(Debug)]
pub(crate) struct Running<'p> {
    progress: &'p Progress,
    number: usize,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.progress.change(|state| {
            state.running.remove(&self.number);
        });
    }
}

#[derive(Debug)]
struct State {
    running: BTreeMap<usize, String>,
    started: usize,
    drawn: Instant,
}

impl Progress {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State {
                running: BTreeMap::new(),
                started: 0,
                drawn: Instant::now(),
            }),
            terminal: std::io::stderr().is_terminal(),
        }
    }

    pub(crate) fn start(&self, label: &str) -> Running<'_> {
        let mut number = 0;
        self.change(|state| {
            number = state.started;
            state.started += 1;
            state.running.insert(number, label.to_owned());
        });
        Running {
            progress: self,
            number,
        }
    }

    pub(crate) fn print(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.terminal {
            true => eprint!("{CLEAR}{text}"),
            false => eprint!("{text}"),
        }
    }

    pub(crate) fn finish(&self) {
        if self.terminal {
            eprint!("{CLEAR}");
        }
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self
            .state
            .lock()
            .expect("no holder of the progress lock panics");
        change(&mut state);
        let interval = match self.terminal {
            true => REDRAWN_EVERY,
            false => REPORTED_EVERY,
        };
        if state.drawn.elapsed() < interval {
            return;
        }
        state.drawn = Instant::now();
        let oldest: Vec<&str> = state
            .running
            .values()
            .take(SHOWN)
            .map(String::as_str)
            .collect();
        let line: String = format!(
            "{} done, {} running: {}",
            state.started - state.running.len(),
            state.running.len(),
            oldest.join(", ")
        )
        .chars()
        .take(WIDTH)
        .collect();
        let mut terminal = std::io::stderr().lock();
        let _ = match self.terminal {
            true => write!(terminal, "{CLEAR}{line}"),
            false => writeln!(terminal, "{line}"),
        };
        let _ = terminal.flush();
    }
}
