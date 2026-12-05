use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_app::prelude::*;
use rikka_ui::Element;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use windows_launch::{Label, LogTail};
use windows_library::AppId;

use crate::manager::Manager;
use crate::services::failed;

const KEPT_LINES: usize = 5_000;
const LINE: f32 = 18.0;
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);

type Lines = Rc<RefCell<VecDeque<String>>>;

struct Follower {
    _stop: OwnedFd,
}

#[derive(State, Default)]
pub(crate) struct Logs {
    #[untracked]
    lines: Lines,
    #[untracked]
    path: Option<PathBuf>,
    #[untracked]
    follower: Option<Follower>,
    #[untracked]
    place: Place,
    #[untracked]
    error: Option<String>,
    revision: Revision,
}

impl std::fmt::Debug for Logs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Logs")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Logs {
    pub(crate) fn stop(&mut self) {
        self.follower = None;
        self.path = None;
        self.error = None;
        self.lines.borrow_mut().clear();
        self.revision.changed();
    }

    fn append(&mut self, path: &Path, added: Vec<String>) {
        if self.path.as_deref() != Some(path) {
            return;
        }
        let mut lines = self.lines.borrow_mut();
        lines.extend(added);
        let excess = lines.len().saturating_sub(KEPT_LINES);
        lines.drain(..excess);
        drop(lines);
        self.revision.changed();
    }

    fn failed(&mut self, path: &Path, error: String) {
        if self.path.as_deref() == Some(path) {
            self.error = Some(error);
            self.revision.changed();
        }
    }
}

impl Manager {
    pub(crate) fn follow_log(&mut self) {
        let Some(app) = self.details.as_ref().map(|details| details.app.clone()) else {
            return;
        };
        let Some(path) = self.sessions.log_of(&app).or_else(|| self.past_log(&app)) else {
            if self.logs.path.is_some() {
                self.logs.stop();
            }
            return;
        };
        if self.logs.path.as_ref() == Some(&path) {
            return;
        }
        self.logs.stop();
        let (stop_reader, stop_writer) = match rustix::pipe::pipe() {
            Ok(pipe) => pipe,
            Err(error) => {
                self.logs.error = Some(error.to_string());
                return;
            }
        };
        self.logs.path = Some(path.clone());
        self.logs.follower = Some(Follower { _stop: stop_writer });
        let sender = self.sender.clone();
        let followed = path.clone();
        spawn_blocking(
            move || follow(&followed, &stop_reader, &sender),
            move |manager: &mut Manager, followed: Result<(), String>| {
                if let Err(error) = followed {
                    manager.logs.failed(&path, error);
                }
            },
        );
    }

    fn past_log(&self, app: &AppId) -> Option<PathBuf> {
        let services = self.services()?;
        let label = Label::new(app.as_str()).ok()?;
        match services.supervisor.latest_log(&label) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(app = app.as_str(), "failed to list past logs: {error}");
                None
            }
        }
    }
}

fn follow(path: &Path, stop: &OwnedFd, sender: &Sender<Manager>) -> Result<(), String> {
    let mut tail = LogTail::open(path, KEPT_LINES).map_err(failed)?;
    deliver(sender, path, tail.lines().map(str::to_owned).collect());
    let mut flushed = Instant::now();
    loop {
        let mut watched = [
            PollFd::new(&tail, PollFlags::IN),
            PollFd::new(stop, PollFlags::IN | PollFlags::HUP),
        ];
        match poll(&mut watched, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(errno) => return Err(errno.to_string()),
        }
        if !watched[1].revents().is_empty() {
            return Ok(());
        }
        let wait = FLUSH_INTERVAL.saturating_sub(flushed.elapsed());
        if !wait.is_zero() && stopped_within(stop, wait)? {
            return Ok(());
        }
        let added = tail.update().map_err(failed)?;
        if added > 0 {
            let lines: Vec<String> = tail.lines().map(str::to_owned).collect();
            let start = lines.len().saturating_sub(added);
            deliver(sender, path, lines[start..].to_vec());
            flushed = Instant::now();
        }
    }
}

fn stopped_within(stop: &OwnedFd, wait: Duration) -> Result<bool, String> {
    let timeout = Timespec::try_from(wait).map_err(failed)?;
    let mut watched = [PollFd::new(stop, PollFlags::IN | PollFlags::HUP)];
    match poll(&mut watched, Some(&timeout)) {
        Ok(ready) => Ok(ready > 0),
        Err(Errno::INTR) => Ok(false),
        Err(errno) => Err(errno.to_string()),
    }
}

fn deliver(sender: &Sender<Manager>, path: &Path, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    let path = path.to_path_buf();
    if sender
        .send_to(move |logs: &mut Logs| logs.append(&path, lines))
        .is_err()
    {
        tracing::debug!("log lines after the window closed");
    }
}

pub(crate) fn view(logs: &Logs) -> Element {
    logs.revision.read();
    if let Some(error) = &logs.error {
        return motion::swap(
            "log-error",
            status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .fill(),
        );
    }
    let count = logs.lines.borrow().len();
    if logs.path.is_none() || count == 0 {
        return motion::swap(
            "log-empty",
            status_page(
                MaterialSymbol::TERMINAL,
                match logs.path {
                    Some(_) => tr!("windows.log.waiting"),
                    None => tr!("windows.log.none"),
                },
            )
            .fill(),
        );
    }
    let lines = Rc::clone(&logs.lines);
    motion::swap(
        ("log", logs.path.clone()),
        jump_to_end(
            lazy_column(count, move |slot| {
                let lines = lines.borrow();
                let Some(line) = lines.get(slot.index) else {
                    return Element::empty();
                };
                text(line.clone())
                    .caption()
                    .family(Family::Monospace)
                    .no_wrap()
                    .any()
            })
            .estimate(LINE)
            .follow(true)
            .place(&logs.place)
            .padding(Inset::all(Space::NORMAL))
            .fill(),
            &logs.place,
        )
        .fill(),
    )
}
