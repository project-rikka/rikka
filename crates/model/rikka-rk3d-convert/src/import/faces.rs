use rikka_mmd::{Pmx, PmxPanel};
use rikka_model_core::{HumanBone, NodeId, PartSlot};
use rikka_rk3d::{
    ElementRef, Expression, Key, MmdPanel, Morph, MorphBind, MorphCategory, Role, Viseme,
};
use rikka_vrm::{ExpressionPreset, Vrm};
use rustc_hash::{FxHashMap, FxHashSet};

use super::Reading;
use super::geometry::MorphPlace;
use crate::mmd_names;

pub(super) fn viseme(preset: ExpressionPreset) -> Option<Viseme> {
    Some(match preset {
        ExpressionPreset::Aa => Viseme::Aa,
        ExpressionPreset::Ih => Viseme::Ih,
        ExpressionPreset::Ou => Viseme::Ou,
        ExpressionPreset::Ee => Viseme::E,
        ExpressionPreset::Oh => Viseme::Oh,
        _ => return None,
    })
}

pub(super) fn listing(panel: PmxPanel) -> Role {
    let panel = match panel {
        PmxPanel::Hidden => MmdPanel::Hidden,
        PmxPanel::Eyebrow => MmdPanel::Eyebrow,
        PmxPanel::Eye => MmdPanel::Eye,
        PmxPanel::Mouth => MmdPanel::Mouth,
        PmxPanel::Other => MmdPanel::Other,
    };
    Role::Mmd { panel }
}

pub(super) fn category(panel: PmxPanel) -> MorphCategory {
    match panel {
        PmxPanel::Eyebrow => MorphCategory::Eyebrow,
        PmxPanel::Eye => MorphCategory::Eye,
        PmxPanel::Mouth => MorphCategory::Mouth,
        PmxPanel::Other | PmxPanel::Hidden => MorphCategory::Other,
    }
}

fn moves(morph: &Morph) -> bool {
    let shape = &morph.shape;
    !shape.points.is_empty() || !shape.uvs.is_empty() || !shape.colors.is_empty()
}

impl Reading<'_> {
    pub(super) fn read_faces(&mut self) {
        let extensions = &self.model.extensions;
        if extensions.get::<Vrm>().is_some() || extensions.get::<Pmx>().is_some() {
            return;
        }
        let expressions = &self.document.body.expressions;
        let shown: FxHashSet<ElementRef> = expressions
            .iter()
            .flat_map(|expression| &expression.morphs)
            .map(|bind| bind.morph.clone())
            .collect();
        let heard: FxHashSet<Role> = expressions
            .iter()
            .flat_map(|expression| expression.roles.iter().cloned())
            .collect();
        let is_shown =
            |place: &MorphPlace| shown.contains(&place.part.element(place.morph.clone()));
        let head = self.head_bones();
        let faces: Vec<(String, Vec<MorphPlace>)> = self
            .named_morphs()
            .into_iter()
            .filter(|(name, places)| {
                !places.is_empty()
                    && !places.iter().any(is_shown)
                    && (ExpressionPreset::recognize(name).is_some()
                        || self.is_facial(places, &head))
            })
            .collect();
        let speaks_mmd = faces
            .iter()
            .any(|(name, _)| !name.is_ascii() && mmd_names::panel(name).is_some());
        let mut presets: FxHashSet<ExpressionPreset> = FxHashSet::default();
        for (index, (name, places)) in faces.into_iter().enumerate() {
            let preset =
                ExpressionPreset::recognize(&name).filter(|preset| presets.insert(*preset));
            let known = mmd_names::panel(&name);
            let mut roles = Vec::new();
            if let Some(preset) = preset {
                let name = preset.name().to_owned();
                roles.push(Role::Vrm { preset: name });
                let sound = viseme(preset).map(|sound| Role::Viseme { sound });
                roles.extend(sound.filter(|sound| !heard.contains(sound)));
            }
            if speaks_mmd {
                roles.push(listing(known.unwrap_or(PmxPanel::Other)));
            }
            let fallback = match preset {
                Some(preset) => preset.name().to_owned(),
                None => format!("expression-{}", index + 1),
            };
            let key = self.expressions.make(&name, &fallback);
            self.categorize(&places, known.map_or(MorphCategory::Face, category));
            let binds = places.into_iter().map(|place| MorphBind {
                morph: place.part.element(place.morph),
                weight: 1.0,
            });
            self.document.body.expressions.push(Expression {
                roles,
                morphs: binds.collect(),
                ..Expression::new(key, name)
            });
        }
    }

    pub(super) fn categorize(&mut self, places: &[MorphPlace], category: MorphCategory) {
        for place in places {
            let morphs = self.parts.get_mut(&place.part);
            let mut morphs = morphs.into_iter().flat_map(|part| &mut part.mesh.morphs);
            if let Some(held) = morphs.find(|held| held.key == place.morph) {
                held.category = category;
            }
        }
    }

    fn named_morphs(&self) -> Vec<(String, Vec<MorphPlace>)> {
        let mut found: Vec<(String, Vec<MorphPlace>)> = Vec::new();
        let mut known: FxHashMap<&str, usize> = FxHashMap::default();
        for (index, node) in self.model.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh else {
                continue;
            };
            let targets = &self.model.mesh(mesh).morph_targets;
            for (target, morph) in targets.iter().enumerate() {
                let at = *known.entry(&morph.name).or_insert_with(|| {
                    found.push((morph.name.clone(), Vec::new()));
                    found.len() - 1
                });
                let places = self.morphs.get(&(NodeId(index as u32), target as u32));
                let places = places.into_iter().flatten();
                let places = places.filter(|place| self.morph(place).is_some_and(moves));
                found[at].1.extend(places.cloned());
            }
        }
        found
    }

    fn morph(&self, place: &MorphPlace) -> Option<&Morph> {
        let part = self.parts.get(&place.part)?;
        part.mesh.morph(place.morph.as_str())
    }

    fn head_bones(&self) -> FxHashSet<Key> {
        let Some(head) = self.bones.find(HumanBone::Head) else {
            return FxHashSet::default();
        };
        let is_below = |at: usize| {
            std::iter::successors(Some(at), |&at| self.bones.parent(at)).any(|at| at == head)
        };
        (0..self.bones.len())
            .filter(|&at| is_below(at))
            .map(|at| self.bones.key(at).clone())
            .collect()
    }

    fn is_facial(&self, places: &[MorphPlace], head: &FxHashSet<Key>) -> bool {
        let is_held = |bone: &ElementRef| head.contains(&bone.key);
        let (mut on_head, mut moved) = (0, 0);
        for place in places {
            let Some((part, morph)) = self.parts.get(&place.part).zip(self.morph(place)) else {
                continue;
            };
            if matches!(part.definition.slot, PartSlot::Hair | PartSlot::Accessories) {
                continue;
            }
            let points = morph.shape.points.iter();
            moved += points.len();
            on_head += match &part.mesh.weights {
                Some(weights) => points
                    .filter_map(|&id| part.mesh.point_index(id))
                    .filter(|&point| {
                        let strongest = weights
                            .row(point)
                            .max_by(|(_, one), (_, other)| one.total_cmp(other));
                        strongest.is_some_and(|(joint, _)| is_held(&weights.joints[joint as usize]))
                    })
                    .count(),
                None if part.definition.attach.as_ref().is_some_and(is_held) => points.len(),
                None => 0,
            };
        }
        on_head * 2 > moved
    }
}
