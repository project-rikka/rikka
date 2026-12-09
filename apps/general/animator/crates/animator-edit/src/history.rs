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

#[derive(Debug)]
struct Step<S, C> {
    serial: u64,
    group: Option<u64>,
    gesture: Option<u64>,
    edits: Vec<(S, C)>,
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
            serial,
            group,
            gesture: None,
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
            serial,
            group: None,
            gesture: Some(gesture),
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
