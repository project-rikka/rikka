use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use animator_cast::{FigureId, PropId};
use animator_garment::{Drape, Prepared, Seating, Shape, hang_point, prepare};
use animator_prop::Holder;
use rikka_model::glam::{Mat3, Mat4, Quat, Vec3};
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_model::{Instance, Model, NodeId};
use rikka_model_gpu::GpuModel;
use rikka_physics::{
    DrapedVertex, LiveCloth, LiveInputs, LivePose, MOST_TICKS, Pace, Tick, Ticker,
};
use rikka_renderer::Renderer;
use rikka_renderer_3d::{Drape as RendererDrape, Frame};
use rustc_hash::FxHashMap;

use crate::StageError;
use crate::physics::PhysicsError;
use crate::props::PropActor;
use crate::render::Render;
use crate::scene::Scene;

const RATE: f32 = 60.0;
const SLOT: usize = 0;
const FEWEST_STEPS: u64 = 90;
const MOST_STEPS: u64 = 720;
const CALM_SPEED: f32 = 0.06;
const CALM_STEPS: u64 = 60;
const LAY_AHEAD: f32 = 0.6;
const LAY_CEILING: f32 = 1.2;
const ABOVE_TARGET: f32 = 0.05;
const WORKER: &str = "rikka-animator-garment";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    Hang,
    Lay {
        on: Option<PropId>,
        beside: FigureId,
    },
    LayAt {
        on: Option<PropId>,
        point: Vec3,
    },
    Drop {
        figure: FigureId,
        frame: Mat4,
        bone: Option<NodeId>,
    },
    Again,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettleOrder {
    pub item: PropId,
    pub start: Start,
}

#[derive(Clone, Debug)]
pub struct Settled {
    pub item: PropId,
    pub rest: Arc<Model>,
    pub parent: Mat4,
    pub world: Mat4,
    pub shape: Shape,
}

type Answer = Result<Prepared, animator_garment::Error>;

enum Plan {
    Seat(Seating),
    Hang {
        holder: Arc<Model>,
        world: Mat4,
        point: Option<Vec3>,
    },
}

impl Plan {
    fn seating(self) -> Seating {
        match self {
            Self::Seat(seating) => seating,
            Self::Hang {
                holder,
                world,
                point,
            } => {
                let point = point.or_else(|| hang_point(&holder)).unwrap_or_else(|| {
                    let bounds = holder.bounds();
                    Vec3::new(bounds.center().x, bounds.max.y, bounds.center().z)
                });
                let (_, rotation, _) = world.to_scale_rotation_translation();
                Seating::Hang {
                    grip: Mat4::from_rotation_translation(rotation, world.transform_point3(point)),
                }
            }
        }
    }
}

enum State {
    Preparing(Receiver<Answer>),
    Draping(Draping),
    Done(Draping),
}

struct Draping {
    live: LiveCloth,
    instance: Instance,
    world: Mat4,
    ticker: Ticker,
    clock: f32,
    calm: u64,
}

struct Run {
    item: PropId,
    rest: Arc<Model>,
    shown: Arc<Model>,
    first: bool,
    state: State,
}

#[derive(Default)]
pub(crate) struct Settling {
    orders: Vec<SettleOrder>,
    runs: Vec<Run>,
    settled: Vec<Settled>,
    held: FxHashMap<PropId, (GpuModel, Instance)>,
}

struct Still<'a>(&'a Instance);

impl LivePose for Still<'_> {
    fn pose(&mut self, _: Tick) -> LiveInputs<'_> {
        LiveInputs::new().figure(SLOT, self.0)
    }
}

impl Settling {
    pub(crate) fn order(&mut self, orders: impl IntoIterator<Item = SettleOrder>) {
        for order in orders {
            self.runs.retain(|run| run.item != order.item);
            self.held.remove(&order.item);
            self.orders.retain(|held| held.item != order.item);
            self.orders.push(order);
        }
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.orders.is_empty() && self.runs.is_empty()
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.orders.is_empty()
            || self
                .runs
                .iter()
                .any(|run| !matches!(run.state, State::Done(_)))
    }

    pub(crate) fn settling(&self) -> Vec<PropId> {
        self.orders
            .iter()
            .map(|order| order.item)
            .chain(
                self.runs
                    .iter()
                    .filter(|run| !matches!(run.state, State::Done(_)))
                    .map(|run| run.item),
            )
            .collect()
    }

    pub(crate) fn take_settled(&mut self) -> Vec<Settled> {
        std::mem::take(&mut self.settled)
    }

    pub(crate) fn hides(&self, item: PropId) -> bool {
        self.runs
            .iter()
            .any(|run| run.item == item && run.first && matches!(run.state, State::Preparing(_)))
    }

    pub(crate) fn drapes(&self, frame: &mut Frame, item: PropId) -> Vec<(NodeId, RendererDrape)> {
        self.runs
            .iter()
            .find(|run| run.item == item)
            .map_or_else(Vec::new, |run| match &run.state {
                State::Draping(draping) | State::Done(draping) => draping.live.drapes(frame, SLOT),
                State::Preparing(_) => Vec::new(),
            })
    }

    pub(crate) fn hold_over(&mut self, item: PropId, gpu: GpuModel, instance: Instance) {
        if self
            .runs
            .iter()
            .any(|run| run.item == item && matches!(run.state, State::Done(_)))
        {
            self.held.insert(item, (gpu, instance));
        }
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = (PropId, &GpuModel, &Instance)> {
        self.held
            .iter()
            .map(|(item, (gpu, instance))| (*item, gpu, instance))
    }
}

impl Render {
    pub(crate) fn settle_garments(&mut self, renderer: &Renderer, scene: &Scene, time: f32) {
        self.forget_stale_settles();
        let orders = std::mem::take(&mut self.settling.orders);
        for order in orders {
            self.start_settle(order, scene, time);
        }
        let runs = std::mem::take(&mut self.settling.runs);
        let mut kept = Vec::with_capacity(runs.len());
        for run in runs {
            match self.advance_settle(renderer, run) {
                Ok(run) => kept.push(run),
                Err(error) => self.fail(StageError::Physics(error)),
            }
        }
        self.settling.runs = kept;
        if self.settling.is_busy() {
            self.dirty = true;
        }
    }

    fn forget_stale_settles(&mut self) {
        let props = &self.props;
        let gpus = &self.prop_gpus;
        let settling = &mut self.settling;
        settling.runs.retain(|run| {
            let Some(actor) = props.iter().find(|actor| actor.id() == run.item) else {
                return false;
            };
            let prop = &actor.member.prop;
            let same_rest = prop
                .rest
                .as_ref()
                .is_some_and(|rest| Arc::ptr_eq(rest, &run.rest));
            let adopted = !Arc::ptr_eq(&prop.model, &run.shown)
                && gpus.contains_key(&run.item)
                && actor.instance.is_some();
            same_rest && !(matches!(run.state, State::Done(_)) && adopted)
        });
        let runs = &settling.runs;
        settling
            .held
            .retain(|item, _| runs.iter().any(|run| run.item == *item));
    }

    fn start_settle(&mut self, order: SettleOrder, scene: &Scene, time: f32) {
        let Some(actor) = self.props.iter().find(|actor| actor.id() == order.item) else {
            return;
        };
        let prop = &actor.member.prop;
        let (Some(rest), Some(garment)) = (prop.rest.clone(), prop.garment_source()) else {
            return;
        };
        let drape = garment.drape;
        let first = garment.shape.is_none();
        let shown = Arc::clone(&prop.model);
        let hang = garment.hang;
        let Some(plan) = self.plan(order, drape, hang, &rest, scene, time) else {
            return;
        };
        let scenery: Vec<Instance> = self
            .props
            .iter()
            .filter(|other| other.id() != order.item && other.visible)
            .filter(|other| other.member.prop.kind.is_drawn())
            .filter_map(|other| other.instance.clone())
            .collect();
        let budget = self.simulation.budget();
        let (send, receive) = channel();
        let notify = self.notify.clone();
        let worked_on = Arc::clone(&rest);
        let spawned = std::thread::Builder::new()
            .name(WORKER.to_owned())
            .spawn(move || {
                let answer = prepare(&worked_on, drape, plan.seating(), &scenery, budget);
                if send.send(answer).is_ok()
                    && let Some(notify) = notify
                {
                    notify();
                }
            });
        if let Err(error) = spawned {
            self.fail(StageError::Physics(PhysicsError::Worker(error)));
            return;
        }
        self.settling.runs.push(Run {
            item: order.item,
            shown,
            rest,
            first,
            state: State::Preparing(receive),
        });
    }

    fn plan(
        &self,
        order: SettleOrder,
        drape: Drape,
        hang: Option<Vec3>,
        rest: &Model,
        scene: &Scene,
        time: f32,
    ) -> Option<Plan> {
        let actor = self.props.iter().find(|actor| actor.id() == order.item)?;
        let world = actor.world();
        let start = match (order.start, drape) {
            (Start::Again, Drape::Hang(_)) => Start::Hang,
            (Start::Again, Drape::Drop | Drape::Lay) => Start::Again,
            (start, _) => start,
        };
        Some(Plan::Seat(match start {
            Start::Hang => {
                return Some(match self.hanger_of(actor, time) {
                    Some(holder) => Plan::Hang {
                        holder: Arc::clone(&holder.member.prop.model),
                        world: holder.world(),
                        point: hang,
                    },
                    None => Plan::Seat(Seating::Keep { world }),
                });
            }
            Start::LayAt { on, point } => Seating::Lay {
                centre: point + Vec3::Y * ABOVE_TARGET,
                turn: on
                    .and_then(|on| self.props.iter().find(|actor| actor.id() == on))
                    .map_or_else(|| yaw_of(world), |target| yaw_of(target.world())),
            },
            Start::Lay {
                on: Some(target), ..
            } => {
                let target = self.props.iter().find(|actor| actor.id() == target)?;
                let bounds = target.instance.as_ref().map_or_else(
                    || {
                        target
                            .member
                            .prop
                            .model
                            .bounds()
                            .transformed(target.world())
                    },
                    Instance::bounds,
                );
                let centre = bounds.center();
                Seating::Lay {
                    centre: Vec3::new(centre.x, bounds.max.y + ABOVE_TARGET, centre.z),
                    turn: yaw_of(target.world()),
                }
            }
            Start::Lay { on: None, beside } => {
                let figure = self.actors.iter().find(|actor| actor.id == beside)?;
                let bounds = figure.instance.bounds();
                let forward = scene
                    .members
                    .iter()
                    .find(|member| member.id == beside)
                    .map_or(Vec3::Z, |member| member.anatomy.forward());
                let facing = figure.instance.transform().transform_vector3(forward);
                let facing = Vec3::new(facing.x, 0.0, facing.z).normalize_or(Vec3::Z);
                let centre = bounds.center() + facing * LAY_AHEAD;
                Seating::Lay {
                    centre: Vec3::new(centre.x, bounds.min.y.max(0.0) + LAY_CEILING, centre.z),
                    turn: facing.x.atan2(facing.z),
                }
            }
            Start::Drop {
                figure,
                frame,
                bone,
            } => {
                let figure = self.actors.iter().find(|actor| actor.id == figure)?;
                let instance = &figure.instance;
                let carried = bone.map_or(Mat4::IDENTITY, |bone| {
                    let rest = instance.model().world_transforms();
                    instance.world(bone)
                        * rest
                            .get(bone.index())
                            .copied()
                            .unwrap_or_default()
                            .inverse()
                });
                let placed = instance.transform() * carried * frame;
                let at = placed.w_axis.truncate();
                Seating::Drop {
                    world: Mat4::from_rotation_translation(
                        Quat::from_rotation_y(yaw_of(placed)),
                        at,
                    ),
                }
            }
            Start::Again => match drape {
                Drape::Lay => Seating::Lay {
                    centre: world.w_axis.truncate() + Vec3::Y * rest.bounds().longest(),
                    turn: yaw_of(world),
                },
                Drape::Drop | Drape::Hang(_) => Seating::Drop { world },
            },
        }))
    }

    fn hanger_of(&self, actor: &PropActor, time: f32) -> Option<&PropActor> {
        let Some(Holder::Item(anchor)) =
            actor.member.prop.motion.anchor_at(time * FRAMES_PER_SECOND)
        else {
            return None;
        };
        self.props
            .iter()
            .find(|holder| holder.member.prop.name == anchor.item)
    }

    fn advance_settle(&mut self, renderer: &Renderer, run: Run) -> Result<Run, PhysicsError> {
        let Run {
            item,
            rest,
            shown,
            first,
            state,
        } = run;
        let state = match state {
            State::Preparing(receiver) => match receiver.try_recv() {
                Ok(answer) => {
                    let Prepared { world, asset } = answer?;
                    let compute = renderer.gpu().compute().map_err(PhysicsError::Compute)?;
                    let mut live = LiveCloth::new(&compute, self.simulation.cloth())?;
                    live.add_figure(SLOT, Arc::new(asset))?;
                    let mut instance = Instance::new(Arc::clone(&rest));
                    instance.set_transform(world);
                    instance.refresh();
                    State::Draping(Draping {
                        live,
                        instance,
                        world,
                        ticker: Ticker::new(RATE),
                        clock: 0.0,
                        calm: 0,
                    })
                }
                Err(TryRecvError::Empty) => State::Preparing(receiver),
                Err(TryRecvError::Disconnected) => return Err(PhysicsError::WorkerStopped),
            },
            State::Draping(mut draping) => {
                draping.clock += MOST_TICKS as f32 / RATE;
                let ticks = draping.ticker.follow(draping.clock, Pace::Playing);
                draping.live.run(&ticks, &mut Still(&draping.instance))?;
                let steps = draping.live.steps();
                let motion = draping.live.motion();
                draping.calm = match motion < CALM_SPEED {
                    true => draping.calm + ticks.ticks().len() as u64,
                    false => 0,
                };
                let rested = steps > FEWEST_STEPS && (motion == 0.0 || draping.calm >= CALM_STEPS);
                match rested || steps >= MOST_STEPS {
                    true => {
                        let drapes = draping.live.read_drapes(SLOT)?;
                        let parent = self
                            .props
                            .iter()
                            .find(|actor| actor.id() == item)
                            .map_or(Mat4::IDENTITY, PropActor::parent);
                        self.settling.settled.push(Settled {
                            item,
                            rest: Arc::clone(&rest),
                            parent,
                            world: draping.world,
                            shape: frozen(&rest, draping.world, &drapes),
                        });
                        if let Some(notify) = &self.notify {
                            notify();
                        }
                        State::Done(draping)
                    }
                    false => State::Draping(draping),
                }
            }
            done @ State::Done(_) => done,
        };
        if let State::Draping(draping) | State::Done(draping) = &state {
            self.place_draped(item, draping.world);
        }
        Ok(Run {
            item,
            rest,
            shown,
            first,
            state,
        })
    }

    fn place_draped(&mut self, item: PropId, world: Mat4) {
        if let Some(instance) = self
            .props
            .iter_mut()
            .find(|actor| actor.id() == item)
            .and_then(|actor| actor.instance.as_mut())
            && instance.transform() != world
        {
            instance.set_transform(world);
            instance.refresh();
        }
    }
}

fn yaw_of(world: Mat4) -> f32 {
    let side = world.x_axis.truncate();
    (-side.z).atan2(side.x)
}

fn frozen(rest: &Model, world: Mat4, drapes: &[(NodeId, Vec<DrapedVertex>)]) -> Shape {
    let mut shape = Shape::of(rest).unwrap_or_default();
    let Some((_, vertices)) = drapes.iter().find(|(node, _)| *node == NodeId(0)) else {
        return shape;
    };
    let local = world.inverse();
    let turn = Mat3::from_mat4(local);
    for (at, draped) in vertices.iter().enumerate().take(shape.len()) {
        let blend = draped.blend.clamp(0.0, 1.0);
        if blend <= 0.0 {
            continue;
        }
        let position = local.transform_point3(draped.position);
        shape.positions[at] = shape.positions[at].lerp(position, blend);
        let normal = (turn * draped.normal).normalize_or_zero();
        shape.normals[at] = shape.normals[at].lerp(normal, blend).normalize_or(normal);
        let tangent = (turn * draped.tangent.truncate()).normalize_or_zero();
        let w = shape.tangents[at].w;
        shape.tangents[at] = shape.tangents[at]
            .truncate()
            .lerp(tangent, blend)
            .normalize_or(tangent)
            .extend(w);
    }
    shape
}
