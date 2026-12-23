use std::sync::Arc;

use animator_cast::{Eye, FigureId, Reforming, Subject, TakePlayback, refined};
use animator_fit::Physique;
use animator_inspector::{Findings, RefineEditing, Refining, SurfacePicking};
use animator_motion::{Mode, Refinement, Take};
use animator_refine::{Comparison, Proceed, Recipe, Request};
use rikka_app::prelude::*;
use rikka_types::CancelToken;
use rustc_hash::FxHashMap;

use crate::animator::Animator;
use crate::animator::subject_motion::SubjectMotion;
use crate::arrival::FigureTarget;

#[derive(Debug, Default)]
pub(super) struct Refinery {
    recipe: Recipe,
    runs: u64,
    running: FxHashMap<FigureId, Running>,
    records: FxHashMap<FigureId, Record>,
}

#[derive(Debug)]
struct Running {
    run: u64,
    onto: Arc<Take>,
    share: f32,
    stop: CancelToken,
}

#[derive(Debug)]
struct Record {
    original: Arc<Take>,
    playback: Option<Arc<TakePlayback>>,
    outcomes: Vec<Outcome>,
    shows_original: bool,
}

#[derive(Debug)]
struct Outcome {
    forms: Vec<Arc<Take>>,
    physique: Option<Arc<Physique>>,
    recipe: Recipe,
}

impl Outcome {
    fn holds(&self, take: &Take) -> bool {
        self.forms.iter().any(|form| form.moves_like(take))
    }

    fn is_current(&self, recipe: &Recipe, physique: Option<&Arc<Physique>>) -> bool {
        let same_shape = match (&self.physique, physique) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            (one, two) => one.is_none() && two.is_none(),
        };
        self.recipe == *recipe && (same_shape || !recipe.fits)
    }
}

pub(super) struct Order {
    figure: FigureTarget,
    source: Take,
    eye: Eye,
    mode: Mode,
    recipe: Recipe,
}

impl Order {
    pub(super) fn run(self, measured: bool, proceed: Proceed<'_>) -> Option<Refined> {
        let reforming = Reforming {
            model: &self.figure.model,
            performer: self.figure.performer(),
            eye: &self.eye,
            bake: None,
        };
        let request = Request {
            recipe: &self.recipe,
            measured,
            proceed,
        };
        let refinement = refined(&self.source, self.mode, reforming, request)?;
        Some(Refined {
            figure: self.figure.id,
            onto: self.figure.take,
            physique: self.figure.physique,
            recipe: self.recipe,
            refinement,
        })
    }
}

pub(super) struct Refined {
    figure: FigureId,
    onto: Arc<Take>,
    physique: Option<Arc<Physique>>,
    recipe: Recipe,
    refinement: Refinement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unadopted {
    Gone,
    Changed,
}

impl Refinery {
    fn outcome_of(&self, id: FigureId, take: &Take) -> Option<(&Record, &Outcome)> {
        let record = self.records.get(&id)?;
        let outcome = record.outcomes.iter().find(|outcome| outcome.holds(take))?;
        Some((record, outcome))
    }

    fn start(&mut self, id: FigureId, onto: Arc<Take>) -> (u64, CancelToken) {
        self.stop(id);
        self.runs += 1;
        let stop = CancelToken::new();
        self.running.insert(
            id,
            Running {
                run: self.runs,
                onto,
                share: 0.0,
                stop: stop.clone(),
            },
        );
        (self.runs, stop)
    }

    fn advance(&mut self, id: FigureId, run: u64, share: f32) {
        if let Some(running) = self.running.get_mut(&id)
            && running.run == run
        {
            running.share = running.share.max(share);
        }
    }

    fn finish(&mut self, id: FigureId, run: u64) -> Option<Running> {
        self.running
            .get(&id)
            .is_some_and(|running| running.run == run)
            .then(|| self.running.remove(&id))?
    }

    fn stop(&mut self, id: FigureId) {
        if let Some(running) = self.running.remove(&id) {
            running.stop.cancel();
        }
    }

    pub(super) fn reformed(&mut self, id: FigureId, before: &Take, after: &Arc<Take>) {
        if let Some(running) = self.running.get_mut(&id)
            && running.onto.moves_like(before)
        {
            running.onto = Arc::clone(after);
        }
        if let Some(record) = self.records.get_mut(&id)
            && let Some(outcome) = record
                .outcomes
                .iter_mut()
                .find(|outcome| outcome.holds(before))
            && !outcome.holds(after)
        {
            outcome.forms.push(Arc::clone(after));
        }
    }

    pub(super) fn show_current(&mut self, id: FigureId) {
        if let Some(record) = self.records.get_mut(&id) {
            record.shows_original = false;
        }
    }

    pub(super) fn forget(&mut self, id: FigureId) {
        self.stop(id);
        self.records.remove(&id);
    }

    pub(super) fn clear(&mut self) {
        for (_, running) in self.running.drain() {
            running.stop.cancel();
        }
        self.records.clear();
    }
}

impl Animator {
    fn refinable(&self) -> Option<(FigureId, &Arc<Take>)> {
        match self.subject {
            Some(Subject::Figure(id)) => Some((id, self.refinable_take(id)?)),
            _ => None,
        }
    }

    fn refinable_take(&self, id: FigureId) -> Option<&Arc<Take>> {
        let figure = self.cast.figure(id)?;
        (figure.is_human() && figure.take.moves_body(figure.target())).then_some(&figure.take)
    }

    pub(crate) fn can_refine(&self) -> bool {
        self.refinable().is_some()
    }

    pub(crate) fn is_refining_open(&self) -> bool {
        self.controls.refining_open && self.can_refine()
    }

    pub(crate) fn is_refining(&self) -> bool {
        !self.refinery.running.is_empty()
    }

    pub(crate) fn toggle_refining(&mut self) {
        self.controls.refining_open = !self.is_refining_open();
    }

    pub(crate) fn can_cancel(&self) -> bool {
        self.picking_surface().is_some() || self.is_refining_open()
    }

    pub(crate) fn cancel(&mut self) {
        match self.picking_surface() {
            Some(_) => self.cancel_surface_pick(),
            None => self.controls.refining_open = false,
        }
    }

    pub(super) fn show_refined(&mut self) {
        let hidden: Vec<(FigureId, Arc<TakePlayback>)> = self
            .cast
            .figures()
            .iter()
            .filter(|figure| {
                let record = self.refinery.records.get(&figure.id);
                record.is_some_and(|record| record.shows_original)
            })
            .filter_map(|figure| Some((figure.id, figure.playback.clone()?)))
            .collect();
        for (id, playback) in hidden {
            self.show_playback(id, playback, Some(0));
        }
    }

    pub(super) fn order_refining(&self, id: FigureId, recipe: Recipe) -> Option<Order> {
        let take = self.refinable_take(id)?;
        let source = match self.refinery.outcome_of(id, take) {
            Some((record, _)) => take.moving_like(&record.original),
            None => (**take).clone(),
        };
        Some(Order {
            figure: FigureTarget::from_figure(self.cast.figure(id)?),
            source,
            eye: self.eye(),
            mode: self.mode,
            recipe,
        })
    }

    pub(super) fn adopt_refined(
        &mut self,
        refined: Refined,
    ) -> Result<Option<Comparison>, Unadopted> {
        let Refined {
            figure: id,
            onto,
            physique,
            recipe,
            refinement: Refinement { take, comparison },
        } = refined;
        let figure = self.cast.figure(id).ok_or(Unadopted::Gone)?;
        if !figure.take.moves_like(&onto) {
            return Err(Unadopted::Changed);
        }
        let playback = figure.playback.clone();
        let take = Arc::new(figure.take.moving_like(&take));
        self.replace(
            Subject::Figure(id),
            Some(SubjectMotion::Take(Arc::clone(&take))),
        );
        let outcome = Outcome {
            forms: vec![take],
            physique,
            recipe,
        };
        let refinery = &mut self.refinery;
        let continues = refinery.outcome_of(id, &onto).is_some();
        match refinery.records.get_mut(&id).filter(|_| continues) {
            Some(record) => record.outcomes.push(outcome),
            None => {
                refinery.records.insert(
                    id,
                    Record {
                        original: onto,
                        playback,
                        outcomes: vec![outcome],
                        shows_original: false,
                    },
                );
            }
        }
        Ok(comparison)
    }
}

impl RefineEditing for Animator {
    fn refining(&self) -> Option<Refining> {
        let (id, take) = self.refinable()?;
        let refinery = &self.refinery;
        let physique = self.cast.figure(id)?.physique.as_ref();
        Some(Refining {
            running: refinery.running.get(&id).map(|running| running.share),
            findings: refinery
                .outcome_of(id, take)
                .map(|(record, outcome)| Findings {
                    is_current: outcome.is_current(&refinery.recipe, physique),
                    shows_original: record.shows_original,
                }),
        })
    }

    fn recipe(&self) -> Recipe {
        self.refinery.recipe
    }

    fn knows_body_shape(&self) -> bool {
        self.refinable()
            .and_then(|(id, _)| self.cast.figure(id))
            .is_some_and(|figure| figure.physique.is_some())
    }

    fn set_recipe(&mut self, recipe: Recipe) {
        self.refinery.recipe = recipe;
    }

    fn refine_motion(&mut self) {
        let Some((id, onto)) = self.refinable().map(|(id, take)| (id, Arc::clone(take))) else {
            return;
        };
        let Some(order) = self.order_refining(id, self.refinery.recipe) else {
            return;
        };
        let (run, stop) = self.refinery.start(id, onto);
        let sender = self.sender.clone();
        let proceed = move |share: f32| {
            let _ = sender.send(move |animator: &mut Animator| {
                animator.refinery.advance(id, run, share);
            });
            !stop.is_cancelled()
        };
        spawn_blocking(
            move || order.run(false, &proceed),
            move |animator: &mut Animator, refined: Option<Refined>| {
                let Some(running) = animator.refinery.finish(id, run) else {
                    return;
                };
                let Some(refined) = refined else {
                    return;
                };
                let onto = running.onto;
                match animator.adopt_refined(Refined { onto, ..refined }) {
                    Ok(_) => animator.reconcile_modes(),
                    Err(Unadopted::Changed) => {
                        animator.notice = Some(tr!("animator.refining.edited"));
                    }
                    Err(Unadopted::Gone) => {}
                }
            },
        );
    }

    fn stop_refining(&mut self) {
        if let Some((id, _)) = self.refinable() {
            self.refinery.stop(id);
        }
    }

    fn show_original(&mut self, on: bool) {
        let Some((id, take)) = self.refinable() else {
            return;
        };
        let Some((record, _)) = self.refinery.outcome_of(id, take) else {
            return;
        };
        let Some(figure) = self.cast.figure(id) else {
            return;
        };
        let playback = match on {
            true => record.playback.as_ref().map(|playback| {
                let original = Arc::new(take.moving_like(&record.original));
                let (performer, eye) = (figure.performer(), self.eye());
                Arc::new(playback.rebind(
                    &figure.model,
                    playback.take(),
                    &original,
                    performer,
                    &eye,
                ))
            }),
            false => figure.playback.clone(),
        };
        let Some(playback) = playback else {
            return;
        };
        self.show_playback(id, playback, Some(0));
        if let Some(record) = self.refinery.records.get_mut(&id) {
            record.shows_original = on;
        }
    }

    fn restore_original(&mut self) {
        let Some((id, take)) = self.refinable() else {
            return;
        };
        let original = self
            .refinery
            .outcome_of(id, take)
            .map(|(record, _)| take.moving_like(&record.original));
        if let Some(original) = original {
            self.replace(
                Subject::Figure(id),
                Some(SubjectMotion::Take(Arc::new(original))),
            );
            self.reconcile_modes();
        }
    }
}
