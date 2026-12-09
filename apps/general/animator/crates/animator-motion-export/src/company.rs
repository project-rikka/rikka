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
        let wanted: Vec<bool> = figures
            .iter()
            .enumerate()
            .map(|(at, figure)| needed(figure) || focused == Some(at))
            .collect();
        let wanted = carriers_of(figures, wanted);
        let actors: Vec<Actor<'_>> = figures
            .iter()
            .enumerate()
            .filter(|(at, _)| wanted[*at])
            .map(|(at, figure)| match focused == Some(at) {
                true => Actor::figure(figure).focused(),
                false => Actor::figure(figure),
            })
            .collect();
        let mut performed = Performance::together(&actors, frames).into_iter();
        let members = figures
            .iter()
            .zip(wanted)
            .map(|(figure, wanted)| (figure, wanted.then(|| performed.next()).flatten()))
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

    pub(crate) fn frame_of(&self, figure: &str, bone: &str, frame: usize) -> Option<Mat4> {
        let (source, performance) = self.members.iter().find(|(held, _)| held.name == figure)?;
        let node = source.bone(bone)?;
        let world = performance.as_ref()?.world(frame, node);
        Some(source.skeleton.frame_from(node, world))
    }

    pub(crate) fn performance_of(&self, figure: &str) -> Option<&Performance> {
        self.members()
            .find_map(|(held, performance)| (held.name == figure).then_some(performance))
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

fn carriers_of(figures: &[FigureSource], mut wanted: Vec<bool>) -> Vec<bool> {
    let mut grown = true;
    while grown {
        grown = false;
        for at in 0..figures.len() {
            if !wanted[at] {
                continue;
            }
            for key in figures[at].take.outside_parents.all_keys() {
                let Some(anchor) = key.parent.anchor() else {
                    continue;
                };
                if let Some(carrier) = figures
                    .iter()
                    .position(|figure| figure.name == anchor.figure)
                    && !wanted[carrier]
                {
                    wanted[carrier] = true;
                    grown = true;
                }
            }
        }
    }
    wanted
}

pub(crate) fn last_carried_frame(figures: &[FigureSource], name: &str) -> u32 {
    last_anchored_frame(figures, &[name.to_owned()])
}

pub(crate) fn last_anchored_frame(figures: &[FigureSource], anchored: &[String]) -> u32 {
    let wanted = figures
        .iter()
        .map(|figure| anchored.contains(&figure.name))
        .collect();
    figures
        .iter()
        .zip(carriers_of(figures, wanted))
        .filter(|(_, wanted)| *wanted)
        .map(|(figure, _)| figure.take.last_frame())
        .max()
        .unwrap_or(0)
}

fn focused_index(figures: &[FigureSource], focus: Option<&str>) -> Option<usize> {
    let named = focus.and_then(|name| figures.iter().position(|figure| figure.name == name));
    named.or((!figures.is_empty()).then_some(0))
}
