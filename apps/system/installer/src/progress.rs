use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{LineWriter, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;

use installer_sys::{Event, Stage};

pub(crate) const TRANSCRIPT: &str = "/tmp/rikka-installer.log";

const TRANSCRIPT_MODE: u32 = 0o644;

const KEPT_LINES: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageState {
    Done,
    Running,
    Pending,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Finished,
    Failed(String),
}

#[derive(Debug, Default)]
pub(crate) struct Progress {
    stages: Vec<Stage>,
    current: Option<Stage>,
    done: Vec<Stage>,
    log: VecDeque<String>,
    outcome: Option<Outcome>,
}

impl Progress {
    pub(crate) fn apply(&mut self, event: Event) {
        match event {
            Event::Planned(stages) => self.stages = stages,
            Event::Entered(stage) => {
                if let Some(previous) = self.current.replace(stage) {
                    self.done.push(previous);
                }
            }
            Event::Log(line) => self.push(&line),
            Event::Finished => {
                if let Some(stage) = self.current.take() {
                    self.done.push(stage);
                }
                self.outcome = Some(Outcome::Finished);
            }
            Event::Failed(message) => {
                self.push(&message);
                self.outcome = Some(Outcome::Failed(message));
            }
        }
    }

    fn push(&mut self, text: &str) {
        for line in text.lines() {
            if self.log.len() == KEPT_LINES {
                self.log.pop_front();
            }
            self.log.push_back(line.to_owned());
        }
    }

    pub(crate) fn stages(&self) -> &[Stage] {
        &self.stages
    }

    pub(crate) fn state_of(&self, stage: Stage) -> StageState {
        if self.done.contains(&stage) {
            StageState::Done
        } else if self.current == Some(stage) {
            match self.outcome {
                Some(Outcome::Failed(_)) => StageState::Failed,
                _ => StageState::Running,
            }
        } else {
            StageState::Pending
        }
    }

    pub(crate) fn current(&self) -> Option<Stage> {
        self.current
    }

    pub(crate) fn fraction(&self) -> f32 {
        if self.stages.is_empty() {
            return 0.0;
        }
        let running = f32::from(u8::from(self.current.is_some())) * 0.5;
        (self.done.len() as f32 + running) / self.stages.len() as f32
    }

    pub(crate) fn log(&self) -> &VecDeque<String> {
        &self.log
    }

    pub(crate) fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }
}

pub(crate) struct Transcript {
    file: Option<LineWriter<File>>,
}

impl Transcript {
    pub(crate) fn create() -> Transcript {
        let opened = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(TRANSCRIPT_MODE)
            .open(TRANSCRIPT);
        let file = match opened {
            Ok(file) => Some(LineWriter::new(file)),
            Err(error) => {
                tracing::warn!("failed to create {TRANSCRIPT}: {error}");
                None
            }
        };
        Transcript { file }
    }

    pub(crate) fn record(&mut self, event: &Event) {
        let (Event::Log(text) | Event::Failed(text)) = event else {
            return;
        };
        let Some(file) = &mut self.file else {
            return;
        };
        if let Err(error) = writeln!(file, "{text}") {
            tracing::warn!("failed to write {TRANSCRIPT}: {error}");
            self.file = None;
        }
    }
}
