use std::sync::Arc;

use animator_cast::{Prop, Subject};
use animator_edit::{Change, Key, KeyId};
use animator_inspector::WardrobeEditing;
use animator_look::Name;
use animator_motion::Take;
use animator_shader_editor::MaterialGraphs;
use animator_sheet::Lane;
use animator_wardrobe::{Outfit, ShownKey, Wardrobe};
use rikka_model::PartSlot;
use rustc_hash::FxHashSet;

use crate::animator::Animator;

pub(super) struct Worn {
    name: Name,
    pub(super) wardrobe: Arc<Wardrobe>,
    pub(super) take: Arc<Take>,
}

impl Animator {
    pub(super) fn worn(&self, wearer: Subject) -> Option<Worn> {
        match wearer {
            Subject::Figure(id) => {
                let figure = self.cast.figure(id)?;
                Some(Worn {
                    name: Name::new(&figure.name),
                    wardrobe: Arc::clone(&figure.wardrobe),
                    take: Arc::clone(&figure.take),
                })
            }
            _ => {
                let prop = &self.cast.prop(wearer)?.prop;
                Some(Worn {
                    name: Name::new(&prop.name),
                    wardrobe: Arc::clone(&prop.wardrobe),
                    take: Arc::clone(&prop.take),
                })
            }
        }
    }

    pub(super) fn dress(&mut self, wearer: Subject, change: impl FnOnce(&mut Outfit)) {
        match wearer {
            Subject::Figure(_) => self.update::<Take>(wearer, |take| change(&mut take.outfit)),
            _ => self.update::<Prop>(wearer, |prop| {
                change(&mut Arc::make_mut(&mut prop.take).outfit)
            }),
        }
    }

    pub(crate) fn key_outfit(&mut self, wearer: Subject, material: String) {
        let Some(worn) = self.worn(wearer) else {
            return;
        };
        let frame = self.transport.frame();
        let shown = worn.take.outfit.is_shown(&material, frame as f32);
        self.lay(
            wearer,
            vec![Key::Outfit(ShownKey {
                material,
                frame,
                shown,
            })],
        );
    }

    fn outfit_keys(frame: u32, materials: &[String], shown: impl Fn(&str) -> bool) -> Vec<Key> {
        ShownKey::for_materials(materials, frame, shown)
            .map(Key::Outfit)
            .collect()
    }

    fn pause_for_keys(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
    }

    fn light_materials(&mut self, wearer: Subject, materials: &[u32]) {
        match wearer {
            Subject::Figure(id) => self.stage.lock().highlight(id, materials),
            _ => {
                if let Some(track) = self.cast.prop(wearer) {
                    let id = track.prop.id;
                    self.stage.lock().highlight_prop(id, materials);
                }
            }
        }
    }
}

impl WardrobeEditing for Animator {
    fn show_garments(&mut self, wearer: Subject, materials: &[String], shown: bool) {
        let Some(worn) = self.worn(wearer) else {
            return;
        };
        if materials
            .iter()
            .any(|material| worn.take.outfit.is_keyed(material))
        {
            self.pause_for_keys();
            let keys = Self::outfit_keys(self.transport.frame(), materials, |_| shown);
            self.lay(wearer, keys);
            return;
        }
        self.dress(wearer, |outfit| {
            for material in materials {
                outfit.rest(material, shown);
            }
        });
    }

    fn toggle_outfit_keys(&mut self, wearer: Subject, materials: &[String]) {
        let Some(worn) = self.worn(wearer) else {
            return;
        };
        self.pause_for_keys();
        let frame = self.transport.frame();
        let outfit = &worn.take.outfit;
        let keyed_here = materials
            .iter()
            .all(|material| outfit.keys.key(material.as_str(), frame).is_some());
        if keyed_here {
            let ids: FxHashSet<KeyId> = materials
                .iter()
                .map(|material| KeyId::new(Lane::Outfit(material.clone()), frame))
                .collect();
            let Some(motion) = self.motion_of(wearer) else {
                return;
            };
            self.commit(wearer, Change::deleting(&motion, &ids));
            return;
        }
        let keys = Self::outfit_keys(frame, materials, |material| {
            outfit.is_shown(material, frame as f32)
        });
        self.lay(wearer, keys);
    }

    fn assign_slot(&mut self, wearer: Subject, material: &str, slot: PartSlot) {
        let Some(guess) = self
            .worn(wearer)
            .and_then(|worn| worn.wardrobe.garment(material).map(|garment| garment.guess))
        else {
            return;
        };
        self.dress(wearer, |outfit| {
            outfit.assign(material, (slot != guess).then_some(slot));
        });
    }

    fn highlight_garments(&mut self, wearer: Subject, materials: &[String]) {
        let Some(worn) = self.worn(wearer) else {
            return;
        };
        if materials.is_empty() {
            let chosen = self.shader.chosen_slots(worn.name).to_vec();
            self.highlight_slots(worn.name, &chosen);
            return;
        }
        let lit: Vec<u32> = worn
            .wardrobe
            .materials(materials.iter().map(String::as_str))
            .map(|material| material.0)
            .collect();
        self.light_materials(wearer, &lit);
    }
}
