use rikka_model::glam::{Mat4, Vec3};

use crate::performance::{Actor, Performance};
use crate::source::FigureSource;

pub(crate) struct Company<'a> {
    members: Vec<(&'a FigureSource, Option<Performance>)>,
}

impl<'a> Company<'a> {
    pub(crate) fn of(
        figures: &'a [FigureSource],
        frames: usize,
        needed: impl Fn(&FigureSource) -> bool,
    ) -> Self {
        Self::gathered(figures, frames, needed, None)
    }

    pub(crate) fn focusing(
        figures: &'a [FigureSource],
        frames: usize,
        needed: impl Fn(&FigureSource) -> bool,
        focus: Option<&str>,
    ) -> Self {
        Self::gathered(figures, frames, needed, focused_index(figures, focus))
    }

    fn gathered(
        figures: &'a [FigureSource],
        frames: usize,
        needed: impl Fn(&FigureSource) -> bool,
        focused: Option<usize>,
    ) -> Self {
        let members = figures
            .iter()
            .enumerate()
            .map(|(at, figure)| {
                let focused = focused == Some(at);
                let performance = (needed(figure) || focused).then(|| {
                    let actor = Actor::figure(figure);
                    let actor = match focused {
                        true => actor.focused(),
                        false => actor,
                    };
                    Performance::of(&actor, frames)
                });
                (figure, performance)
            })
            .collect();
        Self { members }
    }

    pub(crate) fn members(&self) -> impl Iterator<Item = (&'a FigureSource, &Performance)> + '_ {
        self.members
            .iter()
            .filter_map(|(figure, performance)| Some((*figure, performance.as_ref()?)))
    }

    pub(crate) fn locate(&self, figure: &str, bone: &str, frame: usize) -> Option<Mat4> {
        let (source, performance) = self.members.iter().find(|(held, _)| held.name == figure)?;
        Some(performance.as_ref()?.world(frame, source.bone(bone)?))
    }

    pub(crate) fn focus(&self, frame: usize) -> Option<Vec3> {
        self.members
            .iter()
            .filter_map(|(_, performance)| performance.as_ref())
            .find_map(|performance| {
                let focus = &performance.focus;
                focus.get(frame.min(focus.len().checked_sub(1)?)).copied()
            })
    }
}

pub(crate) fn last_anchored_frame(figures: &[FigureSource], anchored: &[String]) -> u32 {
    figures
        .iter()
        .filter(|figure| anchored.contains(&figure.name))
        .map(|figure| figure.take.last_frame())
        .max()
        .unwrap_or(0)
}

fn focused_index(figures: &[FigureSource], focus: Option<&str>) -> Option<usize> {
    let named = focus.and_then(|name| figures.iter().position(|figure| figure.name == name));
    named.or((!figures.is_empty()).then_some(0))
}
