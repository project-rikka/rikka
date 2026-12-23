use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

use animator_assistant::{
    Change, EditRequest, ItemStep, NodeNames, RefineChange, ScreenShown, Step,
};
use animator_cast::Resolution;
use animator_refine::Measures;
use rikka_app::prelude::*;
use rikka_tool::Reply;
use serde_json::{Value as Json, json};

use super::sound::Lengths;
use super::{Answer, Outcome, ServeError, round};
use crate::animator::Animator;
use crate::animator::garments::{Order, Taken, Taking};
use crate::animator::refining::{Order as RefineOrder, Refined, Unadopted};
use crate::arrival::{Media, ReadError, probe_media};

enum Errand {
    Sound(PathBuf),
    Media(PathBuf),
    Garment(Box<Taking>),
    Refine {
        figure: String,
        order: Box<RefineOrder>,
    },
}

#[derive(Default)]
pub(super) struct Readied {
    pub(super) nodes: NodeNames,
    pub(super) lengths: Lengths,
    pub(super) media: BTreeMap<PathBuf, Media>,
    pub(super) garments: VecDeque<(Order, Taken)>,
    pub(super) refined: VecDeque<Refined>,
}

impl Errand {
    fn run(self, readied: &mut Readied) -> Result<(), ServeError> {
        match self {
            Self::Sound(path) => {
                let probe = animator_transport::probe(&path).map_err(ReadError::from)?;
                readied.lengths.insert(path, probe.length);
            }
            Self::Media(path) => {
                let media = probe_media(&path)?;
                readied.media.insert(path, media);
            }
            Self::Garment(taking) => {
                let taken = taking.run()?;
                readied.garments.push_back(taken);
            }
            Self::Refine { figure, order } => {
                let refined = order
                    .run(true, &|_| true)
                    .ok_or(ServeError::NoBodyMotion { name: figure })?;
                readied.refined.push_back(refined);
            }
        }
        Ok(())
    }
}

fn run(errands: Vec<(usize, &'static str, Errand)>) -> Result<Readied, ServeError> {
    let mut readied = Readied::default();
    for (index, op, errand) in errands {
        errand
            .run(&mut readied)
            .map_err(|error| error.at_step(index, op))?;
    }
    Ok(readied)
}

fn measured(measures: &Measures) -> Json {
    json!({
        "trembleDegrees": round(measures.tremble),
        "footSlidingCmPerSecond": round(measures.skating),
        "footFloatingCm": round(measures.floating),
        "strainedShare": round(measures.strained),
        "mechanicalShare": round(measures.mechanical),
        "imbalanceCm": round(measures.imbalance),
        "piercedShare": measures.pierced.map(round),
    })
}

impl Animator {
    pub(super) fn settled(&self) -> Result<(), ServeError> {
        match self.can_file() {
            true => Ok(()),
            false => Err(ServeError::Busy),
        }
    }

    pub(super) fn change(&mut self, request: EditRequest, answer: Answer) {
        let errands = self.settled().and_then(|()| self.errands(&request.steps));
        let errands = match errands {
            Ok(errands) => errands,
            Err(error) => return answer.send(Err(error.leaving_all())),
        };
        if errands.is_empty() {
            return self.apply_change(request, Readied::default(), answer);
        }
        let asked = Cell::new(Some((request, answer)));
        spawn_blocking(
            move || run(errands),
            move |animator: &mut Animator, readied: Result<Readied, ServeError>| {
                let Some((request, answer)) = asked.take() else {
                    return;
                };
                match readied {
                    Ok(readied) => animator.apply_change(request, readied, answer),
                    Err(error) => answer.send(Err(error.leaving_all())),
                }
            },
        );
    }

    fn errands(&self, steps: &[Step]) -> Result<Vec<(usize, &'static str, Errand)>, ServeError> {
        let mut errands = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            let mut errand = |errand| errands.push((index, step.op, errand));
            match &step.change {
                Change::Sound(edits) => edits
                    .ops
                    .iter()
                    .filter_map(|op| op.file().cloned())
                    .for_each(|path| errand(Errand::Sound(path))),
                Change::Item(ItemStep::Screen { change, .. }) => {
                    if let Some(ScreenShown::Video(path) | ScreenShown::Picture(path)) =
                        &change.shown
                    {
                        errand(Errand::Media(path.clone()));
                    }
                }
                Change::TakeOff(change) => {
                    let taking = self
                        .taking_off(change)
                        .map_err(|error| error.at_step(index, step.op))?;
                    errand(Errand::Garment(Box::new(taking)));
                }
                Change::Refine(change) => {
                    let order = self
                        .refining_of(change)
                        .map_err(|error| error.at_step(index, step.op))?;
                    errand(Errand::Refine {
                        figure: change.figure.clone(),
                        order: Box::new(order),
                    });
                }
                _ => {}
            }
        }
        Ok(errands)
    }

    fn refining_of(&self, change: &RefineChange) -> Result<RefineOrder, ServeError> {
        let id = self.figure_called(&change.figure)?;
        self.order_refining(id, change.recipe)
            .ok_or_else(|| ServeError::NoBodyMotion {
                name: change.figure.clone(),
            })
    }

    fn land_refined(&mut self, change: RefineChange, refined: Option<Refined>) -> Outcome {
        let name = change.figure;
        let Some(refined) = refined else {
            return Err(ServeError::NoBodyMotion { name });
        };
        match self.adopt_refined(refined) {
            Ok(comparison) => Ok(comparison.map_or(Json::Null, |comparison| {
                json!({
                    "before": measured(&comparison.before),
                    "after": measured(&comparison.after),
                })
            })),
            Err(Unadopted::Gone) => Err(ServeError::SubjectRemoved { name }),
            Err(Unadopted::Changed) => Err(ServeError::MotionChanged { name }),
        }
    }

    fn apply_change(&mut self, request: EditRequest, mut readied: Readied, answer: Answer) {
        if let Err(error) = self.settled() {
            return answer.send(Err(error.leaving_all()));
        }
        let answer = self.catching_up(answer);
        let EditRequest { name, steps, view } = request;
        let unregistered = self.stage.lock().unregistered();
        let picked = self.timeline.picked();
        let savepoint = self.history.savepoint();
        let (standing, subject) = (self.history.position(), self.subject);
        let notice = self.notice.take();
        let mut outcomes: Vec<Json> = Vec::new();
        let mut failure = None;
        let mut group = None;
        self.in_undo_group(|animator| {
            group = animator.undo_group;
            for (index, Step { op, change }) in steps.into_iter().enumerate() {
                let outcome = animator
                    .apply_step(change, &mut readied)
                    .and_then(|outcome| match animator.notice.take() {
                        Some(notice) => Err(ServeError::Refused(notice.to_string())),
                        None => Ok(outcome),
                    });
                match outcome {
                    Ok(Json::Null) => {}
                    Ok(outcome) => outcomes.push(json!({
                        "step": index + 1,
                        "op": op,
                        "result": outcome,
                    })),
                    Err(error) => {
                        failure = Some(error.at_step(index, op));
                        return;
                    }
                }
            }
        });
        self.notice = notice;
        if let Some(error) = failure {
            for (subject, edit) in self.history.rollback(savepoint).into_iter().rev() {
                self.replay(subject, &edit, false);
            }
            self.subject = subject.filter(|subject| self.cast.subjects().contains(subject));
            self.refresh();
            self.stage.lock().restore_unregistered(unregistered);
            self.timeline.pick(picked);
            return self.finish(answer, Err(error.leaving_all()));
        }
        if self.history.position() == standing {
            return self.finish(
                answer,
                Ok(Reply::new(format!(
                    "Nothing changed: \"{name}\" left the scene as it was."
                ))),
            );
        }
        if let Some(group) = group {
            self.history.name(group, name.as_str());
        }
        self.refresh();
        self.note_seen();
        let mut said = format!("Done: \"{name}\" is one undo step.");
        for outcome in &outcomes {
            said.push('\n');
            said.push_str(&outcome.to_string());
        }
        match view {
            Some(view) => self.render(view, Some(said), answer),
            None => answer.send(Ok(Reply::new(said))),
        }
    }

    fn apply_step(&mut self, change: Change, readied: &mut Readied) -> Outcome {
        match change {
            Change::Pose { figure, keys } => self.pose_keys(&figure, keys),
            Change::Cloth {
                figure,
                physics,
                gravity,
                feel,
                pieces,
            } => self.set_cloth(&figure, physics, gravity, &feel, &pieces),
            Change::Outfit(change) => self.wear(&change),
            Change::TakeOff(change) => match readied.garments.pop_front() {
                Some((order, taken)) => self.land_garment(&change, order, taken),
                None => Err(ServeError::NothingToExtract),
            },
            Change::Parent(change) => self.set_parent(&change),
            Change::Hold(change) => self.grip_garment_of(&change),
            Change::Release {
                figure,
                hand,
                frame,
            } => self.let_go(&figure, hand, frame),
            Change::Bones(change) => self.key_bones(change),
            Change::Refine(change) => self.land_refined(change, readied.refined.pop_front()),
            Change::Clear { subject } => self.clear_keys(&subject),
            Change::Camera(keys) => self.key_camera(&keys),
            Change::Follow { bone, frame } => self.key_follow(bone.as_ref(), frame),
            Change::Cut { camera, frame } => self.key_cut_to(camera, frame),
            Change::Keys(request) => self.work_keys(&request),
            Change::CopyKeys(copy) => self.copy_keys_of(&copy),
            Change::Graph(edits) => self.edit_graph(&edits, &mut readied.nodes),
            Change::Materials(edits) => self.set_materials(&edits),
            Change::LookKeys(keys) => self.key_look(&keys, &readied.nodes),
            Change::ResetLook(reset) => self.reset_look_graphs(reset),
            Change::Wind(edit) => {
                self.set_wind(&edit);
                Ok(Json::Null)
            }
            Change::Sound(edits) => self.apply_sound_edits(&edits, &readied.lengths),
            Change::Item(step) => self.change_item(step, &readied.media),
            Change::Liquid(step) => self.change_liquid(step),
            Change::Output { width, height } => self.size_output(width, height),
        }
    }

    fn size_output(&mut self, width: u32, height: u32) -> Outcome {
        let resolution = Resolution::new(width, height)
            .filter(|resolution| resolution.is_even())
            .ok_or(ServeError::BadSize { width, height })?;
        self.resize_output(resolution);
        Ok(Json::Null)
    }
}
