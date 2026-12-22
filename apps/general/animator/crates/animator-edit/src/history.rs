use crate::change::Change;

const DEPTH: usize = 256;

pub trait Undoable: Clone {
    fn is_empty(&self) -> bool;
}

impl Undoable for Change {
    fn is_empty(&self) -> bool {
        Change::is_empty(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Position {
    step: Option<u64>,
    era: u64,
}

#[derive(Clone, Debug)]
struct Step<S, C> {
    opened: u64,
    serial: u64,
    group: Option<u64>,
    gesture: Option<u64>,
    name: Option<String>,
    edits: Vec<(S, C)>,
}

/// One recorded step: its name, when it was given one, and its edits in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recorded<'a, S, C> {
    pub name: Option<&'a str>,
    pub edits: &'a [(S, C)],
}

impl<S, C> Step<S, C> {
    fn recorded(&self) -> Recorded<'_, S, C> {
        Recorded {
            name: self.name.as_deref(),
            edits: &self.edits,
        }
    }
}

/// Where a history stood, to return to when a run of edits fails halfway.
#[derive(Debug)]
pub struct Savepoint<S, C> {
    serials: u64,
    undone: Vec<Step<S, C>>,
}

/// What happened to a history after a [`Position`] was taken.
#[derive(Clone, Debug, PartialEq)]
pub enum Since<'a, S, C> {
    /// The steps recorded on top of it, oldest first.
    Made(Vec<Recorded<'a, S, C>>),
    /// The position is no longer among the done steps.
    Moved,
}

#[derive(Debug)]
pub struct History<S, C = Change> {
    done: Vec<Step<S, C>>,
    undone: Vec<Step<S, C>>,
    serials: u64,
    era: u64,
}

impl<S, C> Default for History<S, C> {
    fn default() -> Self {
        Self {
            done: Vec::new(),
            undone: Vec::new(),
            serials: 0,
            era: 0,
        }
    }
}

impl<S: Copy + PartialEq, C: Undoable> History<S, C> {
    pub fn record(&mut self, subject: S, edit: C) {
        self.record_in(None, subject, edit);
    }

    pub fn record_in(&mut self, group: Option<u64>, subject: S, edit: C) {
        if edit.is_empty() {
            return;
        }
        self.undone.clear();
        let serial = self.next_serial();
        if let Some(step) = self.done.last_mut()
            && group.is_some()
            && step.group == group
        {
            step.serial = serial;
            step.edits.push((subject, edit));
            return;
        }
        self.push(Step {
            opened: serial,
            serial,
            group,
            gesture: None,
            name: None,
            edits: vec![(subject, edit)],
        });
    }

    pub fn record_gesture(
        &mut self,
        gesture: u64,
        subject: S,
        edit: C,
        merge: impl FnOnce(&mut C, C),
    ) {
        let serial = self.next_serial();
        if let Some(step) = self.done.last_mut()
            && step.gesture == Some(gesture)
            && let [(held, last)] = step.edits.as_mut_slice()
            && *held == subject
        {
            self.undone.clear();
            step.serial = serial;
            merge(last, edit);
            if last.is_empty() {
                self.done.pop();
            }
            return;
        }
        if edit.is_empty() {
            return;
        }
        self.undone.clear();
        self.push(Step {
            opened: serial,
            serial,
            group: None,
            gesture: Some(gesture),
            name: None,
            edits: vec![(subject, edit)],
        });
    }

    pub fn seal(&mut self) {
        if let Some(step) = self.done.last_mut() {
            step.gesture = None;
        }
    }

    fn next_serial(&mut self) -> u64 {
        self.serials += 1;
        self.serials
    }

    #[must_use]
    pub fn position(&self) -> Position {
        Position {
            step: self.done.last().map(|step| step.serial),
            era: self.era,
        }
    }

    /// Names the latest step when it holds the edits of `group`.
    pub fn name(&mut self, group: u64, name: impl Into<String>) {
        if let Some(step) = self
            .done
            .last_mut()
            .filter(|step| step.group == Some(group))
        {
            step.name = Some(name.into());
        }
    }

    /// The done steps, oldest first.
    pub fn past(&self) -> impl DoubleEndedIterator<Item = Recorded<'_, S, C>> {
        self.done.iter().map(Step::recorded)
    }

    /// The undone steps, the next to redo first.
    pub fn future(&self) -> impl DoubleEndedIterator<Item = Recorded<'_, S, C>> {
        self.undone.iter().rev().map(Step::recorded)
    }

    /// What was recorded after `position`, or nothing when the history stands there.
    #[must_use]
    pub fn since(&self, position: Position) -> Option<Since<'_, S, C>> {
        if self.position() == position {
            return None;
        }
        let from = match position.step {
            _ if position.era != self.era => None,
            None => Some(0),
            Some(serial) => self
                .done
                .iter()
                .position(|step| (step.opened..=step.serial).contains(&serial))
                .map(|at| at + 1),
        };
        Some(match from {
            Some(from) => Since::Made(self.done[from..].iter().map(Step::recorded).collect()),
            None => Since::Moved,
        })
    }

    #[must_use]
    pub fn savepoint(&self) -> Savepoint<S, C> {
        Savepoint {
            serials: self.serials,
            undone: self.undone.clone(),
        }
    }

    /// Forgets every step recorded after `savepoint` and hands its edits back, oldest
    /// first, to be reverted.
    pub fn rollback(&mut self, savepoint: Savepoint<S, C>) -> Vec<(S, C)> {
        let kept = self
            .done
            .iter()
            .position(|step| step.opened > savepoint.serials)
            .unwrap_or(self.done.len());
        self.undone = savepoint.undone;
        self.done
            .split_off(kept)
            .into_iter()
            .flat_map(|step| step.edits)
            .collect()
    }

    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.era += 1;
    }

    fn push(&mut self, step: Step<S, C>) {
        self.done.push(step);
        if self.done.len() > DEPTH {
            self.done.remove(0);
        }
    }

    pub fn undo(&mut self) -> Option<Vec<(S, C)>> {
        let mut step = self.done.pop()?;
        step.gesture = None;
        let edits = step.edits.clone();
        self.undone.push(step);
        Some(edits)
    }

    pub fn redo(&mut self) -> Option<Vec<(S, C)>> {
        let step = self.undone.pop()?;
        let edits = step.edits.clone();
        self.done.push(step);
        Some(edits)
    }

    pub fn forget(&mut self, subject: S) {
        self.era += 1;
        for steps in [&mut self.done, &mut self.undone] {
            for step in steps.iter_mut() {
                step.edits.retain(|(owner, _)| *owner != subject);
            }
            steps.retain(|step| !step.edits.is_empty());
        }
    }

    pub fn edits(&self) -> impl Iterator<Item = &C> {
        self.done
            .iter()
            .chain(&self.undone)
            .flat_map(|step| step.edits.iter().map(|(_, edit)| edit))
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}
