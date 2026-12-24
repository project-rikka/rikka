use std::sync::Arc;

use animator_cast::{FigureId, LoadedProp, Prop, PropId, Subject, read_model};
use animator_edit::Key;
use animator_garment::{Drape, Dressed, Garment, Grip, Origin, extract_named};
use animator_inspector::{GarmentEditing, TakeOff, WardrobeEditing};
use animator_look::{LookEdit, Name, SlotEdit};
use animator_prop::{Holder, PropKey, PropLevels, PropSetting, PropSource};
use animator_stage::{PickSubject, SettleOrder, Settled, Start, SurfaceHit};
use animator_wardrobe::ShownKey;
use rikka_app::prelude::*;
use rikka_model::PartSlot;
use rikka_model::glam::Mat4;
use rikka_model::mmd::VmdCurve;
use rikka_model::{MaterialId, Model, NodeId};
use rikka_renderer::Uploads;
use rustc_hash::FxHashMap;

use super::Animator;
use super::subject_motion::SubjectMotion;
use crate::arrival::ReadError;
use crate::wording;

#[derive(Debug, Default)]
pub(crate) struct Garments {
    groups: FxHashMap<PropId, u64>,
}

pub(super) struct Taken {
    prop: Prop,
    prepared: rikka_model_gpu::Prepared,
    frame: Mat4,
    bone: Option<NodeId>,
}

#[derive(Clone, Debug)]
pub(super) struct Order {
    pub(super) figure: FigureId,
    pub(super) materials: Vec<String>,
    pub(super) slot: PartSlot,
    pub(super) origin: Origin,
    pub(super) at: u32,
}

pub(super) struct Taking {
    order: Order,
    model: Arc<Model>,
    garment: Garment,
    uploads: Option<Uploads>,
}

impl Taking {
    pub(super) fn run(self) -> Result<(Order, Taken), ReadError> {
        let extraction = extract_named(&self.model, &self.garment.materials)?;
        let LoadedProp { prop, prepared } = Prop::garment(
            String::new(),
            self.garment,
            Dressed {
                rest: extraction.model.clone(),
                shown: extraction.model,
            },
            self.uploads.as_ref(),
        );
        let taken = Taken {
            prop,
            prepared,
            frame: extraction.frame,
            bone: extraction.bone,
        };
        Ok((self.order, taken))
    }
}

pub(super) fn drape_for(how: TakeOff, slot: PartSlot) -> Drape {
    match how {
        TakeOff::HangOn(_) => Drape::Hang(Grip::for_slot(slot)),
        TakeOff::LayOn(_) | TakeOff::LayOnFloor => Drape::Lay,
        TakeOff::Drop => Drape::Drop,
    }
}

impl Animator {
    pub(super) fn taking(&self, order: Order, drape: Drape) -> Option<Taking> {
        let figure = self.cast.figure(order.figure)?;
        Some(Taking {
            model: Arc::clone(&figure.model),
            garment: Garment {
                model: figure.cloth.model_file()?.clone(),
                materials: order.materials.clone(),
                drape,
                origin: order.origin,
                hang: None,
                shape: None,
            },
            uploads: self.stage.lock().uploads(),
            order,
        })
    }

    fn begin_take_off(&mut self, order: Order, how: TakeOff) {
        let drape = drape_for(how, order.slot);
        let Some(taking) = self.taking(order, drape) else {
            return;
        };
        spawn_blocking(
            move || taking.run(),
            move |animator: &mut Animator, taken: Result<(Order, Taken), ReadError>| match taken {
                Ok((order, taken)) => {
                    animator.arrive_garment(order, how, taken, None);
                }
                Err(error) => {
                    animator.notice = Some(Label::from(animator_ui::error_chain(&error)));
                }
            },
        );
    }

    pub(super) fn arrive_garment(
        &mut self,
        order: Order,
        how: TakeOff,
        taken: Taken,
        name: Option<String>,
    ) -> Option<String> {
        let figure = self.cast.figure(order.figure)?;
        let figure_name = figure.name.clone();
        let materials: Vec<MaterialId> = figure
            .wardrobe
            .materials(order.materials.iter().map(String::as_str))
            .collect();
        let Taken {
            mut prop,
            prepared,
            frame,
            bone,
        } = taken;
        prop.name = self.cast.unique_item_name(
            &name.unwrap_or_else(|| wording::garment_name(&figure_name, order.slot, order.origin)),
        );
        let item = prop.name.clone();
        let taking = order.origin == Origin::TakenOff;
        if taking && order.at > 0 {
            for (frame, value) in [(0, 0.0), (order.at, 1.0)] {
                let _ = prop.motion.tracks_mut().insert(PropKey {
                    setting: PropSetting::Visible,
                    frame,
                    value,
                    curve: VmdCurve::LINEAR,
                });
            }
        }
        let id = prop.id;
        self.stage.lock().supply_prop(id, prepared);
        let mut group = None;
        self.in_undo_group(|animator| {
            if taking {
                let keys = ShownKey::for_materials(&order.materials, order.at, |_| false)
                    .map(Key::Outfit)
                    .collect();
                animator.lay(Subject::Figure(order.figure), keys);
            }
            prop.motion.anchor = match how {
                TakeOff::HangOn(item) | TakeOff::LayOn(item) => animator
                    .cast
                    .item(item)
                    .map(|track| Holder::item(track.prop.name.clone(), None)),
                TakeOff::LayOnFloor | TakeOff::Drop => None,
            };
            animator.replace(Subject::Item(id), Some(SubjectMotion::Prop(Arc::new(prop))));
            animator.copy_slots(&figure_name, &item, &materials);
            group = animator.undo_group;
        });
        if let Some(group) = group {
            self.garments.groups.insert(id, group);
        }
        let start = match how {
            TakeOff::HangOn(_) => Start::Hang,
            TakeOff::LayOn(on) => Start::Lay {
                on: Some(on),
                beside: order.figure,
            },
            TakeOff::LayOnFloor => Start::Lay {
                on: None,
                beside: order.figure,
            },
            TakeOff::Drop => Start::Drop {
                figure: order.figure,
                frame,
                bone,
            },
        };
        self.stage.lock().settle(SettleOrder { item: id, start });
        self.refresh();
        Some(item)
    }

    fn copy_slots(&mut self, figure: &str, item: &str, materials: &[MaterialId]) {
        let look = Arc::clone(&self.cast.look().motion);
        let worn = Name::new(figure);
        let edits: Vec<SlotEdit> = materials
            .iter()
            .filter_map(|material| {
                let slot = look.slots.slot(worn, material.0)?.clone();
                Some(SlotEdit::Replace {
                    figure: Name::new(item),
                    material: material.0,
                    slot: Some(slot),
                })
            })
            .collect();
        if edits.is_empty() {
            return;
        }
        if let Err(error) = self.edit_look(LookEdit::Slots(SlotEdit::Batch(edits)), None) {
            self.notice = Some(Label::from(error.to_string()));
        }
    }

    pub(crate) fn adopt_settled(&mut self) {
        let settled = self.stage.lock().take_settled();
        for settled in settled {
            self.adopt(settled);
        }
    }

    fn adopt(&mut self, settled: Settled) {
        let found = self.cast.items().iter().find_map(|track| {
            let rest = track.prop.rest.as_ref()?;
            let garment = track.prop.garment_source()?;
            Arc::ptr_eq(rest, &settled.rest).then(|| (track.prop.id, garment.clone()))
        });
        let Some((id, garment)) = found else {
            return;
        };
        let mut shown = (*settled.rest).clone();
        if let Err(error) = settled.shape.apply(&mut shown) {
            self.notice = Some(Label::from(animator_ui::error_chain(&error)));
            return;
        }
        let local = settled.parent.inverse() * settled.world;
        let garment = garment.settled(settled.shape);
        let group = self.garments.groups.remove(&id);
        self.in_group(group, |animator| {
            animator.update::<Prop>(Subject::Item(id), |prop| {
                *prop = prop.settled(garment, shown);
                prop.motion.levels = PropLevels {
                    scale: 1.0,
                    ..prop.motion.levels.placed_at(local)
                };
            });
        });
    }

    fn regarment(
        &mut self,
        item: PropId,
        start: Start,
        change: impl FnOnce(&mut Prop, &Garment) -> Garment,
    ) {
        let mut group = None;
        self.in_undo_group(|animator| {
            animator.update::<Prop>(Subject::Item(item), |prop| {
                if let Some(garment) = prop.garment_source().cloned() {
                    let changed = change(prop, &garment);
                    prop.source = Some(PropSource::Garment(changed));
                }
            });
            group = animator.undo_group;
        });
        if let Some(group) = group {
            self.garments.groups.insert(item, group);
        }
        self.stage.lock().settle(SettleOrder { item, start });
    }

    pub(super) fn hang_point_picked(&mut self, item: PropId, hit: &SurfaceHit) {
        let point = hit.local.point;
        self.regarment(item, Start::Hang, |_, garment| Garment {
            hang: Some(point),
            ..garment.clone()
        });
    }

    pub(super) fn lay_picked(&mut self, item: PropId, hit: &SurfaceHit) {
        let on = match hit.subject {
            PickSubject::Prop(on) => self
                .cast
                .item(on)
                .map(|track| (on, track.prop.name.clone())),
            PickSubject::Figure(_) | PickSubject::Floor => None,
        };
        let point = hit.world.point;
        let start = Start::LayAt {
            on: on.as_ref().map(|(id, _)| *id),
            point,
        };
        let holder = on.map(|(_, name)| Holder::item(name, None));
        self.regarment(item, start, |prop, garment| {
            prop.motion.anchor = holder;
            Garment {
                drape: Drape::Lay,
                ..garment.clone()
            }
        });
    }
}

impl GarmentEditing for Animator {
    fn take_off(
        &mut self,
        figure: FigureId,
        materials: &[String],
        slot: PartSlot,
        how: TakeOff,
        origin: Origin,
    ) {
        if materials.is_empty() {
            return;
        }
        if self.transport.is_playing() {
            self.transport.pause();
        }
        self.begin_take_off(
            Order {
                figure,
                materials: materials.to_vec(),
                slot,
                origin,
                at: self.transport.frame(),
            },
            how,
        );
    }

    fn settle_garment(&mut self, item: PropId) {
        if self
            .cast
            .item(item)
            .is_some_and(|track| track.prop.garment_source().is_some())
        {
            self.garments.groups.remove(&item);
            self.stage.lock().settle(SettleOrder {
                item,
                start: Start::Again,
            });
        }
    }

    fn grip_garment(&mut self, item: PropId, grip: Grip) {
        if grip.validate().is_err() {
            return;
        }
        self.regarment(item, Start::Again, |_, garment| Garment {
            drape: Drape::Hang(grip),
            ..garment.clone()
        });
    }

    fn hang_garment(&mut self, item: PropId, on: PropId) {
        let Some(holder) = self.cast.item(on).map(|track| track.prop.name.clone()) else {
            return;
        };
        let holder = Holder::item(holder, None);
        if let Err(refusal) = self.cast.admits(item, &holder) {
            self.notice = Some(wording::holder_refused(&refusal));
            return;
        }
        let slot = self.slot_of_garment(item);
        self.regarment(item, Start::Hang, |prop, garment| {
            prop.motion.anchor = Some(holder);
            let grip = garment.drape.grip().unwrap_or_else(|| Grip::for_slot(slot));
            Garment {
                drape: Drape::Hang(grip),
                hang: None,
                ..garment.clone()
            }
        });
    }

    fn reset_hang_point(&mut self, item: PropId) {
        self.regarment(item, Start::Hang, |_, garment| Garment {
            hang: None,
            ..garment.clone()
        });
    }

    fn put_back_on(&mut self, item: PropId, keep: bool) {
        let Some(garment) = self
            .cast
            .item(item)
            .and_then(|track| track.prop.garment_source())
            .filter(|garment| garment.origin == Origin::TakenOff)
            .cloned()
        else {
            return;
        };
        let Some(figure) = self.wearer_of(item) else {
            return;
        };
        self.in_undo_group(|animator| {
            animator.show_garments(Subject::Figure(figure), &garment.materials, true);
            if !keep {
                animator.garments.groups.remove(&item);
                animator.replace(Subject::Item(item), None);
                animator.subject = Some(Subject::Figure(figure));
            }
        });
        self.refresh();
    }

    fn is_settling(&self, item: PropId) -> bool {
        self.stage.lock().is_settling(item)
    }

    fn wearer_of(&self, item: PropId) -> Option<FigureId> {
        let garment = self.cast.item(item)?.prop.garment_source()?.clone();
        self.cast
            .figures()
            .iter()
            .find(|figure| figure.cloth.model_file() == Some(&garment.model))
            .map(|figure| figure.id)
    }
}

impl Animator {
    fn slot_of_garment(&self, item: PropId) -> PartSlot {
        let Some(garment) = self
            .cast
            .item(item)
            .and_then(|track| track.prop.garment_source())
        else {
            return PartSlot::Other;
        };
        let names = garment.materials.iter().map(String::as_str);
        PartSlot::guess(names)
    }
}

pub(crate) fn read_garment(garment: &Garment) -> Result<Dressed, ReadError> {
    let figure = read_model(&garment.model)?;
    Ok(garment.dressed(&figure)?)
}
