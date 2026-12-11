use std::sync::{Arc, mpsc};

use animator_cast::{FigureId, PropId};
use animator_geometry::{Filter, Hit, PosedMesh, Posing, Ray, Snapshot, nearest};
use rikka_model::glam::{Mat3, Mat4, Vec3};
use rikka_model::{Instance, MaterialId};
use rikka_ui::Watchers;
use tokio::sync::oneshot;

use crate::physics::FLOOR;
use crate::render::Render;
use crate::scene::Scene;
use crate::{Stage, StageError};

const WORKER: &str = "rikka-animator-pick";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickSubject {
    Figure(FigureId),
    Prop(PropId),
    Floor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropTargets {
    AllBut(PropId),
    One(PropId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickFilter {
    pub props: PropTargets,
    pub figures: bool,
    pub floor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    pub subject: PickSubject,
    pub material: Option<u32>,
    pub local: SurfacePoint,
    pub world: SurfacePoint,
}

pub type PickReply = oneshot::Receiver<Option<SurfaceHit>>;

#[derive(Debug)]
pub(crate) struct Pick {
    ray: Ray,
    filter: PickFilter,
    done: oneshot::Sender<Option<SurfaceHit>>,
    watchers: Watchers,
}

struct Candidate {
    subject: PickSubject,
    posing: Snapshot,
    hidden: Vec<MaterialId>,
}

struct Job {
    ray: Ray,
    candidates: Vec<Candidate>,
    floor: bool,
    done: oneshot::Sender<Option<SurfaceHit>>,
    watchers: Watchers,
}

#[derive(Debug)]
pub(crate) struct Picker {
    jobs: mpsc::Sender<Job>,
}

impl Picker {
    fn spawn() -> std::io::Result<Self> {
        let (jobs, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name(WORKER.to_owned())
            .spawn(move || {
                for job in receiver {
                    if job.done.is_closed() {
                        continue;
                    }
                    let hit = pick_among(&job.ray, &job.candidates, job.floor);
                    let _ = job.done.send(hit);
                    job.watchers.repaint();
                }
            })?;
        Ok(Self { jobs })
    }
}

impl Stage {
    pub fn view_projection(&self) -> Option<Mat4> {
        self.outputs.view_projection
    }

    pub fn pick(&mut self, ray: Ray, filter: PickFilter) -> PickReply {
        let (done, reply) = oneshot::channel();
        self.picks.push(Pick {
            ray,
            filter,
            done,
            watchers: self.watchers.clone(),
        });
        self.roused = true;
        self.watchers.repaint();
        reply
    }

    pub fn hover_surface(&mut self, hovered: Option<(PickSubject, u32)>) {
        let wanted = hovered.map(|(subject, material)| {
            let materials: Arc<[MaterialId]> = Arc::new([MaterialId(material)]);
            (subject, materials)
        });
        if self.scene.hovered != wanted {
            self.change().hovered = wanted;
        }
    }
}

impl Scene {
    pub(crate) fn highlighted(&self, subject: PickSubject) -> Option<&[MaterialId]> {
        if let Some((hovered, materials)) = &self.hovered {
            return (*hovered == subject).then_some(&materials[..]);
        }
        match subject {
            PickSubject::Figure(id) => self
                .highlight
                .as_ref()
                .filter(|(figure, _)| *figure == id)
                .map(|(_, materials)| &materials[..]),
            PickSubject::Prop(id) => self
                .prop_highlight
                .as_ref()
                .filter(|(prop, _)| *prop == id)
                .map(|(_, materials)| &materials[..]),
            PickSubject::Floor => None,
        }
    }
}

impl Render {
    pub(crate) fn answer_picks(&mut self) {
        for pick in std::mem::take(&mut self.picks) {
            if pick.done.is_closed() {
                continue;
            }
            let candidates = self.candidates(&pick);
            let picker = match self.picker.take() {
                Some(picker) => picker,
                None => match Picker::spawn() {
                    Ok(picker) => picker,
                    Err(error) => return self.fail(StageError::Picker(error)),
                },
            };
            let job = Job {
                ray: pick.ray,
                candidates,
                floor: pick.filter.floor,
                done: pick.done,
                watchers: pick.watchers,
            };
            if picker.jobs.send(job).is_ok() {
                self.picker = Some(picker);
            }
        }
    }

    fn candidates(&self, pick: &Pick) -> Vec<Candidate> {
        let meets = |instance: &Instance| pick.ray.meets(&instance.bounds()).is_some();
        let figures = self
            .actors
            .iter()
            .filter(|_| pick.filter.figures)
            .filter(|actor| actor.visible && meets(&actor.instance))
            .map(|actor| Candidate {
                subject: PickSubject::Figure(actor.id),
                posing: Snapshot::of(&actor.instance),
                hidden: actor.hidden.clone(),
            });
        let props = self
            .props
            .iter()
            .filter(|actor| match pick.filter.props {
                PropTargets::AllBut(id) => actor.id() != id,
                PropTargets::One(id) => actor.id() == id,
            })
            .filter(|actor| actor.visible && !self.settling.hides(actor.id()))
            .filter_map(|actor| {
                let instance = actor.instance.as_ref().filter(|instance| meets(instance))?;
                Some(Candidate {
                    subject: PickSubject::Prop(actor.id()),
                    posing: Snapshot::of(instance),
                    hidden: actor.hidden().to_vec(),
                })
            });
        figures.chain(props).collect()
    }
}

fn pick_among(ray: &Ray, candidates: &[Candidate], floor: bool) -> Option<SurfaceHit> {
    let models = candidates.iter().filter_map(|candidate| {
        let posed = PosedMesh::new(&candidate.posing, Filter::Except(&candidate.hidden));
        let hit = posed.cast(ray)?;
        Some(((candidate.subject, candidate.posing_transform()), hit))
    });
    let ground = floor
        .then(|| ray.onto_level(FLOOR))
        .flatten()
        .map(|distance| {
            (
                (PickSubject::Floor, Mat4::IDENTITY),
                Hit {
                    triangle: 0,
                    material: None,
                    distance,
                    point: ray.at(distance),
                    normal: Vec3::Y,
                },
            )
        });
    let ((subject, transform), hit) = nearest(models.chain(ground))?;
    let turn = Mat3::from_mat4(transform);
    Some(SurfaceHit {
        subject,
        material: hit.material.map(|material| material.0),
        local: SurfacePoint {
            point: transform.inverse().transform_point3(hit.point),
            normal: (turn.transpose() * hit.normal).normalize_or(hit.normal),
        },
        world: SurfacePoint {
            point: hit.point,
            normal: hit.normal,
        },
    })
}

impl Candidate {
    fn posing_transform(&self) -> Mat4 {
        Posing::transform(&self.posing)
    }
}
