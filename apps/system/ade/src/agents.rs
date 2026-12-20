use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    Working,
    Asking,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Busy {
    pub(crate) thread: String,
    pub(crate) title: String,
    pub(crate) doing: Doing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Agents {
    pub(crate) root: PathBuf,
    pub(crate) busy: Vec<Busy>,
    pub(crate) occupied: bool,
    pub(crate) shown: String,
    pub(crate) failed: Option<String>,
}

impl Agents {
    pub(crate) fn doing(&self) -> Option<Doing> {
        match () {
            _ if self.busy.iter().any(|busy| busy.doing == Doing::Asking) => Some(Doing::Asking),
            _ if self.busy.is_empty() => None,
            _ => Some(Doing::Working),
        }
    }

    pub(crate) fn busy(&self, thread: &str) -> Option<&Busy> {
        self.busy.iter().find(|busy| busy.thread == thread)
    }
}
