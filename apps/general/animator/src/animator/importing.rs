use animator_cast::Subject;
use rikka_model::ModelFile;

use super::Animator;
use crate::arrival::{Arriving, Choice, Package, Placement, Settled, Usage};

#[derive(Debug)]
pub(crate) struct Choosing {
    choice: Choice,
    usage: Usage,
}

impl Choosing {
    pub(crate) fn choice(&self) -> &Choice {
        &self.choice
    }

    pub(crate) fn usage(&self) -> Usage {
        self.usage
    }
}

#[derive(Debug)]
pub(crate) struct MemberChoice {
    package: Package,
    chosen: usize,
}

impl MemberChoice {
    pub(crate) fn package(&self) -> &Package {
        &self.package
    }

    pub(crate) fn chosen(&self) -> usize {
        self.chosen
    }
}

impl Animator {
    pub(super) fn pick(&mut self, package: Package) {
        self.loading.members.push_back(MemberChoice {
            chosen: package.preferred,
            package,
        });
    }

    pub(crate) fn member_choice(&self) -> Option<&MemberChoice> {
        self.loading.members.front()
    }

    pub(crate) fn choose_member(&mut self, chosen: usize) {
        if let Some(choice) = self.loading.members.front_mut()
            && chosen < choice.package.members.len()
        {
            choice.chosen = chosen;
        }
    }

    pub(crate) fn settle_member(&mut self) {
        let Some(MemberChoice { package, chosen }) = self.loading.members.pop_front() else {
            return;
        };
        let Some(member) = package.members.into_iter().nth(chosen) else {
            return;
        };
        self.queue(
            Arriving::Models(vec![ModelFile::new(package.path).with_member(member.name)]),
            package.placement,
        );
    }

    pub(crate) fn skip_member(&mut self) {
        self.loading.members.pop_front();
    }

    pub(super) fn choose(&mut self, choice: Choice) {
        let usage = match choice.figure && self.subject_figure().is_none() {
            true => Usage::Figure { clip: None },
            false => Usage::Motion { clip: 0 },
        };
        self.loading.choices.push_back(Choosing { choice, usage });
    }

    pub(crate) fn choosing(&self) -> Option<&Choosing> {
        self.loading.choices.front()
    }

    pub(crate) fn subject_figure(&self) -> Option<&str> {
        let Some(Subject::Figure(id)) = self.subject else {
            return None;
        };
        self.cast.figure(id).map(|figure| figure.name.as_str())
    }

    pub(crate) fn choose_usage(&mut self, as_figure: bool) {
        if let Some(choosing) = self.loading.choices.front_mut() {
            choosing.usage = match (as_figure, choosing.usage) {
                (true, Usage::Motion { clip }) => Usage::Figure { clip: Some(clip) },
                (false, Usage::Figure { clip }) => Usage::Motion {
                    clip: clip.unwrap_or(0),
                },
                (_, usage) => usage,
            };
        }
    }

    pub(crate) fn choose_clip(&mut self, clip: Option<usize>) {
        if let Some(choosing) = self.loading.choices.front_mut() {
            choosing.usage = match (choosing.usage, clip) {
                (Usage::Figure { .. }, clip) => Usage::Figure { clip },
                (Usage::Motion { .. }, Some(clip)) => Usage::Motion { clip },
                (usage, None) => usage,
            };
        }
    }

    pub(crate) fn can_settle(&self) -> bool {
        self.choosing()
            .is_some_and(|choosing| match choosing.usage {
                Usage::Figure { .. } => choosing.choice.figure,
                Usage::Motion { .. } => self.subject_figure().is_some(),
            })
    }

    pub(crate) fn settle_choice(&mut self) {
        if !self.can_settle() {
            return;
        }
        let Some(choosing) = self.loading.choices.pop_front() else {
            return;
        };
        self.queue(
            Arriving::Settled(Settled {
                file: choosing.choice.file,
                model: choosing.choice.model,
                usage: choosing.usage,
            }),
            Placement::Figure,
        );
    }

    pub(crate) fn skip_choice(&mut self) {
        self.loading.choices.pop_front();
    }
}
