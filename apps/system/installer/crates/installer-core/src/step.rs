use crate::{answers::Answers, restore::Start};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    Welcome,
    Restore,
    Network,
    Region,
    Storage,
    Account,
    Apps,
    System,
    Summary,
    Install,
}

impl Step {
    pub const ALL: &'static [Step] = &[
        Step::Welcome,
        Step::Restore,
        Step::Network,
        Step::Region,
        Step::Storage,
        Step::Account,
        Step::Apps,
        Step::System,
        Step::Summary,
        Step::Install,
    ];

    pub const POINT_OF_NO_RETURN: Step = Step::Install;

    #[must_use]
    pub fn is_shown(self, answers: &Answers) -> bool {
        match self {
            Self::Restore => answers.start != Start::Fresh,
            _ => true,
        }
    }

    #[must_use]
    pub fn path(answers: &Answers) -> Vec<Step> {
        Self::ALL
            .iter()
            .copied()
            .filter(|step| step.is_shown(answers))
            .collect()
    }

    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|step| *step == self)
            .unwrap_or_default()
    }

    #[must_use]
    pub fn next(self, answers: &Answers) -> Option<Self> {
        Self::ALL[self.index() + 1..]
            .iter()
            .copied()
            .find(|step| step.is_shown(answers))
    }

    #[must_use]
    pub fn previous(self, answers: &Answers) -> Option<Self> {
        Self::ALL[..self.index()]
            .iter()
            .rev()
            .copied()
            .find(|step| step.is_shown(answers))
    }
}
