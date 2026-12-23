use std::sync::Arc;

use animator_body::{Body, Faces};
use animator_cast::{Eye, Figure, FigureId, Performer, Reforming, Subject, reformed};
use animator_fit::Physique;
use animator_motion::{CameraMotion, Mode, MotionBake, Take};
use rikka_app::prelude::*;
use rikka_model::Model;
use rustc_hash::FxHashMap;

use crate::animator::Animator;
use crate::animator::edit::{Edit, Pair};
use crate::animator::subject_motion::SubjectMotion;
use crate::wording;

pub(crate) type Then = Box<dyn FnOnce(&mut Animator) + Send>;

#[derive(Default)]
pub(crate) struct Modes {
    target: Option<Mode>,
    converting: bool,
    announced: Option<Label>,
    then: Vec<(Mode, Then)>,
    twins: FxHashMap<FigureId, Twin>,
}

impl std::fmt::Debug for Modes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Modes")
            .field("target", &self.target)
            .field("converting", &self.converting)
            .finish_non_exhaustive()
    }
}

struct Twin {
    takes: [Arc<Take>; 2],
    physique: Option<Arc<Physique>>,
    camera: Option<Arc<CameraMotion>>,
}

impl Twin {
    fn other_than(&self, take: &Arc<Take>) -> Option<&Arc<Take>> {
        let [one, two] = &self.takes;
        match (Arc::ptr_eq(one, take), Arc::ptr_eq(two, take)) {
            (true, _) => Some(two),
            (_, true) => Some(one),
            _ => None,
        }
    }
}

fn same<T>(one: &Option<Arc<T>>, two: &Option<Arc<T>>) -> bool {
    match (one, two) {
        (Some(one), Some(two)) => Arc::ptr_eq(one, two),
        (one, two) => one.is_none() && two.is_none(),
    }
}

struct Reformed {
    id: FigureId,
    before: Arc<Take>,
    after: Arc<Take>,
    physique: Option<Arc<Physique>>,
}

struct Snapshot {
    id: FigureId,
    model: Arc<Model>,
    body: Arc<Body>,
    physique: Option<Arc<Physique>>,
    faces: Arc<Faces>,
    take: Arc<Take>,
    bake: Option<Arc<MotionBake>>,
}

impl Snapshot {
    fn of(figure: &Figure) -> Option<Self> {
        Some(Self {
            id: figure.id,
            model: Arc::clone(&figure.model),
            body: figure.body.clone()?,
            physique: figure.physique.clone(),
            faces: Arc::clone(&figure.faces),
            take: Arc::clone(&figure.take),
            bake: figure
                .playback
                .as_ref()
                .filter(|playback| Arc::ptr_eq(playback.take(), &figure.take))
                .and_then(|playback| playback.motion_bake().cloned()),
        })
    }

    fn reformed(self, mode: Mode, eye: &Eye) -> Reformed {
        let performer = Performer {
            body: Some(&self.body),
            physique: self.physique.as_ref(),
            faces: &self.faces,
        };
        let reforming = Reforming {
            model: &self.model,
            performer,
            eye,
            bake: self.bake.as_deref(),
        };
        let after =
            reformed(&self.take, mode, reforming).map_or_else(|| Arc::clone(&self.take), Arc::new);
        Reformed {
            id: self.id,
            before: self.take,
            after,
            physique: self.physique,
        }
    }
}

impl Animator {
    pub(crate) fn switch_mode(&mut self) {
        let mode = self.modes.target.unwrap_or(self.mode).toggled();
        self.enter_mode(mode, None);
    }

    pub(crate) fn enter_mode(&mut self, mode: Mode, then: Option<Then>) {
        self.modes.then.extend(then.map(|then| (mode, then)));
        self.modes.target = Some(mode);
        self.reform();
    }

    pub(super) fn reconcile_modes(&mut self) {
        self.enter_mode(self.modes.target.unwrap_or(self.mode), None);
    }

    pub(super) fn cancel_reform(&mut self) {
        self.modes.target = None;
        self.modes.then.clear();
        if !self.modes.converting {
            self.unannounce();
        }
    }

    pub(super) fn forget_modes(&mut self) {
        self.cancel_reform();
        self.modes.twins.clear();
    }

    pub(super) fn forget_twin(&mut self, id: FigureId) {
        self.modes.twins.remove(&id);
    }

    fn needs(&self, figure: &Figure, mode: Mode) -> bool {
        figure.body.is_some() && !figure.is_keyed_for(mode)
    }

    fn twin_of(&self, figure: &Figure) -> Option<Arc<Take>> {
        let camera = self.camera_motion();
        self.modes
            .twins
            .get(&figure.id)
            .filter(|twin| same(&twin.physique, &figure.physique) && same(&twin.camera, &camera))
            .and_then(|twin| twin.other_than(&figure.take))
            .cloned()
    }

    fn reform(&mut self) {
        let Some(mode) = self.modes.target else {
            return;
        };
        let mut ready = Vec::new();
        let mut pending = Vec::new();
        for figure in self
            .cast
            .figures()
            .iter()
            .filter(|figure| self.needs(figure, mode))
        {
            match self.twin_of(figure) {
                Some(after) => ready.push(Reformed {
                    id: figure.id,
                    before: Arc::clone(&figure.take),
                    after,
                    physique: figure.physique.clone(),
                }),
                None => pending.extend(Snapshot::of(figure)),
            }
        }
        if pending.is_empty() {
            self.adopt_mode(mode, ready);
            return;
        }
        if self.modes.converting {
            return;
        }
        self.modes.converting = true;
        let notice = wording::reforming(mode);
        self.modes.announced = Some(notice.clone());
        self.notice = Some(notice);
        let eye = self.eye();
        spawn_blocking(
            move || {
                pending
                    .into_iter()
                    .map(|snapshot| snapshot.reformed(mode, &eye))
                    .collect::<Vec<Reformed>>()
            },
            |animator: &mut Animator, converted: Vec<Reformed>| animator.land_reformed(converted),
        );
    }

    fn remember(&mut self, reformed: Reformed) {
        let camera = self.camera_motion();
        let Reformed {
            id,
            before,
            after,
            physique,
        } = reformed;
        self.modes.twins.insert(
            id,
            Twin {
                takes: [before, after],
                physique,
                camera,
            },
        );
    }

    fn land_reformed(&mut self, converted: Vec<Reformed>) {
        self.modes.converting = false;
        for reformed in converted {
            if self.cast.figure(reformed.id).is_some() {
                self.remember(reformed);
            }
        }
        match self.modes.target {
            Some(_) => self.reform(),
            None => self.unannounce(),
        }
    }

    fn unannounce(&mut self) {
        if let Some(announced) = self.modes.announced.take()
            && self.notice.as_ref() == Some(&announced)
        {
            self.notice = None;
        }
    }

    fn adopt_mode(&mut self, mode: Mode, ready: Vec<Reformed>) {
        self.modes.target = None;
        self.unannounce();
        if mode != self.mode || !ready.is_empty() {
            self.in_undo_group(|animator| {
                animator.record(Subject::Look, Edit::Mode(Pair::new(animator.mode, mode)));
                animator.set_mode(mode);
                for reformed in ready {
                    animator
                        .refinery
                        .reformed(reformed.id, &reformed.before, &reformed.after);
                    animator.set_take(reformed.id, Arc::clone(&reformed.after));
                    animator.record(
                        Subject::Figure(reformed.id),
                        Edit::Replaced(Pair::new(
                            Some(SubjectMotion::Take(Arc::clone(&reformed.before))),
                            Some(SubjectMotion::Take(Arc::clone(&reformed.after))),
                        )),
                    );
                    animator.remember(reformed);
                }
            });
            self.refresh();
        }
        for (wanted, then) in std::mem::take(&mut self.modes.then) {
            if wanted == mode {
                then(self);
            }
        }
    }
}
