use std::collections::{BTreeMap, BTreeSet};

use rikka_rk3d::{Document, ElementRef, Hidden, Key, OutfitMenu, PartRef, Resolved, Scope, Worn};
use rikka_unity::{ModelObject, UnityYaml};
use rustc_hash::FxHashMap;

use super::assets::Assets;
use super::avatar::{Avatar, finish, stem_of};
use super::descriptor::describe;
use super::dynamics::Dynamics;
use super::prefab::{Added, Holder, Prefab, Record};
use super::script::Script;
use super::{UnityNeed, rank};
use crate::error::{Error, Result};
use crate::export::Cuts;

const WHAT: &str = "wardrobe";
const NAME: &str = "Wardrobe";
const PARTS: &str = "Parts";
const EFFECTS: &str = "Wardrobe Effects";
const OUTFIT_PARAMETER: &str = "Wardrobe/Outfit";
const PART_PARAMETER: &str = "Wardrobe/Part";
const TOGGLE: i32 = 102;
const SUBMENU: i32 = 103;
const FROM_CHILDREN: i32 = 1;
const SET_SHAPE: i32 = 1;
const VERTEX_UNION: i32 = 0;
const ANY_VERTEX: i32 = 0;
const MATERIAL_ID: i64 = 2_100_000;
const PERCENT: f32 = 100.0;
const UV_CHANNELS: usize = 8;

#[derive(Clone, Debug, Default)]
struct State {
    shown: BTreeSet<PartRef>,
    hidden: BTreeMap<PartRef, Vec<u32>>,
    morphs: BTreeMap<ElementRef, f32>,
}

impl State {
    fn new(document: &Document, resolved: &Resolved) -> State {
        let mut state = State {
            morphs: resolved.morphs.clone(),
            ..State::default()
        };
        for (place, worn) in &resolved.parts {
            let Some(part) = document.part(place) else {
                continue;
            };
            let hidden = worn.hidden.faces(&part.mesh);
            if hidden.len() < part.mesh.face_count() {
                state.shown.insert(place.clone());
            }
            if !hidden.is_empty() {
                state.hidden.insert(place.clone(), hidden);
            }
        }
        state
    }
}

fn without(faces: &[u32], taken: &[u32]) -> Vec<u32> {
    let is_free = |face: &u32| taken.binary_search(face).is_err();
    faces.iter().copied().filter(is_free).collect()
}

#[derive(Clone, Debug, Default)]
struct Effect {
    morphs: BTreeMap<ElementRef, f32>,
    gone: BTreeSet<PartRef>,
    cuts: BTreeMap<PartRef, Vec<u32>>,
}

impl Effect {
    fn add(&mut self, before: &State, after: &State, only: Option<&PartRef>) {
        let is_meant = |place: &PartRef| only.is_none_or(|only| only == place);
        for (morph, value) in &after.morphs {
            let is_meant = matches!(&morph.scope, Scope::Part(place) if is_meant(place));
            if is_meant && before.morphs.get(morph) != Some(value) {
                self.morphs.insert(morph.clone(), *value);
            }
        }
        let gone = before.shown.difference(&after.shown);
        self.gone
            .extend(gone.filter(|place| is_meant(place)).cloned());
        for (place, hidden) in &after.hidden {
            if !is_meant(place) || !after.shown.contains(place) {
                continue;
            }
            let was = before.hidden.get(place).map_or(&[][..], Vec::as_slice);
            let added = without(hidden, was);
            if !added.is_empty() {
                let cut = self.cuts.entry(place.clone()).or_default();
                cut.extend(added);
                cut.sort_unstable();
                cut.dedup();
            }
        }
    }
}

struct Dress {
    name: String,
    whole: Resolved,
    base: State,
    alone: BTreeMap<PartRef, State>,
    effects: BTreeMap<PartRef, Effect>,
}

impl Dress {
    fn new(document: &Document, key: &Key) -> Result<Dress> {
        let whole = document.resolve(Some(key))?;
        let loose: BTreeSet<PartRef> = whole
            .parts
            .iter()
            .filter(|(_, worn)| worn.optional)
            .map(|(place, _)| place.clone())
            .collect();
        let with = |on: &[&PartRef]| -> Result<State> {
            let off = loose
                .iter()
                .filter(|place| !on.contains(place))
                .cloned()
                .collect();
            let resolved = document.resolve_without(Some(key), &off)?;
            Ok(State::new(document, &resolved))
        };
        let base = with(&[])?;
        let alone = loose
            .iter()
            .map(|place| Ok((place.clone(), with(&[place])?)))
            .collect::<Result<BTreeMap<PartRef, State>>>()?;
        let mut effects: BTreeMap<PartRef, Effect> = BTreeMap::new();
        for (place, state) in &alone {
            let effect = effects.entry(place.clone()).or_default();
            effect.add(&base, state, None);
        }
        let places: Vec<&PartRef> = loose.iter().collect();
        for (index, &one) in places.iter().enumerate() {
            for &other in &places[index + 1..] {
                let both = with(&[one, other])?;
                for (place, covered) in [(one, other), (other, one)] {
                    let effect = effects.entry(place.clone()).or_default();
                    effect.add(&alone[covered], &both, Some(covered));
                }
            }
        }
        let name = match &document.outfits[key].definition.name {
            name if name.is_empty() => key.to_string(),
            name => name.clone(),
        };
        Ok(Dress {
            name,
            whole,
            base,
            alone,
            effects,
        })
    }

    fn hidden(&self, place: &PartRef) -> &[u32] {
        let state = self.alone.get(place).unwrap_or(&self.base);
        state.hidden.get(place).map_or(&[], Vec::as_slice)
    }

    fn hidden_sets(&self, place: &PartRef) -> impl Iterator<Item = &Vec<u32>> {
        let cuts = self.effects.values().map(|effect| &effect.cuts);
        std::iter::once(&self.base.hidden)
            .chain(cuts)
            .filter_map(move |held| held.get(place))
    }

    fn shown(&self) -> BTreeSet<PartRef> {
        let mut shown = self.base.shown.clone();
        for (place, state) in &self.alone {
            shown.extend(state.shown.contains(place).then(|| place.clone()));
        }
        for effect in self.effects.values() {
            shown.retain(|place| !effect.gone.contains(place));
        }
        shown
    }
}

struct Cutting {
    removed: BTreeMap<PartRef, Vec<u32>>,
    cells: BTreeMap<PartRef, FxHashMap<u32, u32>>,
    sets: BTreeMap<PartRef, BTreeMap<Vec<u32>, Vec<u32>>>,
}

impl Cutting {
    fn new(document: &Document, dresses: &[Dress]) -> Cutting {
        let mut cutting = Cutting {
            removed: BTreeMap::new(),
            cells: BTreeMap::new(),
            sets: BTreeMap::new(),
        };
        let parts: BTreeSet<&PartRef> = dresses
            .iter()
            .flat_map(|dress| dress.whole.parts.keys())
            .collect();
        for place in parts {
            let Some(part) = document.part(place) else {
                continue;
            };
            let mut hidden = dresses
                .iter()
                .filter(|dress| dress.whole.parts.contains_key(place))
                .map(|dress| dress.hidden(place));
            let mut always = hidden.next().unwrap_or_default().to_vec();
            for other in hidden {
                always.retain(|face| other.binary_search(face).is_ok());
            }
            let all = part.mesh.face_count() - always.len();
            let mut sets: BTreeSet<Vec<u32>> = dresses
                .iter()
                .flat_map(|dress| dress.hidden_sets(place))
                .map(|hidden| without(hidden, &always))
                .collect();
            sets.retain(|set| !set.is_empty() && set.len() < all);
            let mut signatures: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
            for (index, set) in sets.iter().enumerate() {
                for &face in set {
                    signatures.entry(face).or_default().push(index);
                }
            }
            let kinds: BTreeSet<&Vec<usize>> = signatures.values().collect();
            let numbers: BTreeMap<&Vec<usize>, u32> = kinds.into_iter().zip(1..).collect();
            if !sets.is_empty() {
                let cells = signatures
                    .iter()
                    .map(|(face, signature)| (*face, numbers[signature]))
                    .collect();
                cutting.cells.insert(place.clone(), cells);
            }
            let divided = sets
                .iter()
                .enumerate()
                .map(|(index, set)| {
                    let cells = numbers
                        .iter()
                        .filter(|(signature, _)| signature.contains(&index))
                        .map(|(_, cell)| *cell)
                        .collect();
                    (set.clone(), cells)
                })
                .collect();
            cutting.sets.insert(place.clone(), divided);
            cutting.removed.insert(place.clone(), always);
        }
        cutting
    }

    fn cells(&self, place: &PartRef, hidden: &[u32]) -> Option<&[u32]> {
        let set = without(hidden, self.removed.get(place)?);
        self.sets.get(place)?.get(&set).map(Vec::as_slice)
    }
}

pub(super) fn write(assets: &mut Assets<'_>, menu: &OutfitMenu) -> Result<()> {
    let document = assets.document;
    let dresses = menu
        .outfits
        .iter()
        .map(|key| Dress::new(document, key))
        .collect::<Result<Vec<Dress>>>()?;
    let first = menu
        .outfits
        .iter()
        .position(|key| *key == menu.first)
        .unwrap_or(0);
    let Some(worn_first) = dresses.get(first) else {
        return Err(Error::NoMesh);
    };
    let height = worn_first.whole.floor_offset;
    if dresses
        .iter()
        .any(|dress| dress.whole.floor_offset != height)
    {
        return Err(Error::FloorOffsets);
    }
    let moves_bones = document.body.definition.shapes.iter().any(|(key, shape)| {
        let value = |dress: &Dress| dress.whole.shapes.get(key).copied();
        !shape.bones.is_empty()
            && dresses
                .iter()
                .any(|dress| value(dress) != value(worn_first))
    });
    if moves_bones {
        assets.lose(format!(
            "the outfits change measures that move bones, which stay as \"{}\" has them",
            worn_first.name
        ));
    }

    let cutting = Cutting::new(document, &dresses);
    let resolved = joined(&dresses, first);
    let cuts = Cuts {
        removed: cutting.removed.clone(),
        cells: cutting.cells.clone(),
    };
    let stem = stem_of(assets, NAME);
    let avatar = Avatar::new(assets, resolved, cuts, WHAT, &stem)?;
    for (place, cells) in &cutting.cells {
        let maps = document
            .part(place)
            .map_or(0, |part| part.mesh.uv_maps.len());
        if !cells.is_empty() && maps >= UV_CHANNELS {
            assets.lose(format!(
                "\"{place}\" has no room for the UV map that hides its covered faces"
            ));
        }
    }
    let mut prefab = avatar.prefab(assets, WHAT);
    assets.needs.insert(UnityNeed::VrchatSdk);
    assets.needs.insert(UnityNeed::ModularAvatar);
    describe(assets, &avatar, &mut prefab);
    let mut dynamics = Dynamics::new(&avatar);
    dynamics.write(assets, &mut prefab);
    rank::check(assets, &avatar, &dynamics.counts, NAME);

    let mut wardrobe = Wardrobe {
        document,
        avatar: &avatar,
        prefab: &mut prefab,
        dynamics: &dynamics.parts,
        cutting: &cutting,
        dresses: &dresses,
        first,
        materials: BTreeMap::new(),
    };
    for (place, (_, guid)) in &assets.materials {
        wardrobe
            .materials
            .insert(place.clone(), UnityYaml::native(MATERIAL_ID, *guid));
    }
    let slots = wardrobe.changing_materials();
    for material in slots.values().flatten() {
        if let Some((_, guid)) = assets.material(material) {
            wardrobe
                .materials
                .insert(material.clone(), UnityYaml::native(MATERIAL_ID, guid));
        }
    }
    wardrobe.write(&slots);
    finish(assets, prefab, WHAT, &stem);
    Ok(())
}

fn joined(dresses: &[Dress], first: usize) -> Resolved {
    let mut resolved = dresses[first].whole.clone();
    for worn in resolved.parts.values_mut() {
        worn.hidden = Hidden::Nothing;
    }
    for dress in dresses {
        for (place, worn) in &dress.whole.parts {
            if resolved.parts.contains_key(place) {
                continue;
            }
            let worn = Worn {
                hidden: Hidden::Nothing,
                ..worn.clone()
            };
            resolved.parts.insert(place.clone(), worn);
            let scope = Scope::Part(place.clone());
            let morphs = dress.whole.morphs.iter();
            resolved.morphs.extend(
                morphs
                    .filter(|(morph, _)| morph.scope == scope)
                    .map(|(morph, value)| (morph.clone(), *value)),
            );
        }
        for notice in &dress.whole.notices {
            if !resolved.notices.contains(notice) {
                resolved.notices.push(notice.clone());
            }
        }
    }
    resolved
}

type Slots = BTreeMap<ElementRef, Vec<ElementRef>>;

struct Wardrobe<'a> {
    document: &'a Document,
    avatar: &'a Avatar,
    prefab: &'a mut Prefab,
    dynamics: &'a BTreeMap<PartRef, Added>,
    cutting: &'a Cutting,
    dresses: &'a [Dress],
    first: usize,
    materials: BTreeMap<ElementRef, UnityYaml>,
}

impl Wardrobe<'_> {
    fn write(&mut self, slots: &Slots) {
        let always: BTreeSet<PartRef> = self
            .avatar
            .built
            .parts
            .keys()
            .filter(|place| {
                self.dresses
                    .iter()
                    .all(|dress| dress.base.shown.contains(place))
            })
            .cloned()
            .collect();
        let shown_first = self.dresses[self.first].shown();
        for (place, part) in &self.avatar.built.parts {
            if !shown_first.contains(place) {
                self.prefab.change(
                    ModelObject::GameObject,
                    self.avatar.path(part.node),
                    "m_IsActive",
                    0,
                );
                if let Some(&held) = self.dynamics.get(place) {
                    self.prefab.set_active(held, false);
                }
            }
        }

        let menu = self.prefab.add_child(None, NAME);
        self.prefab
            .add_component(Holder::Added(menu), Script::MenuInstaller, {
                let mut fields = Record::default();
                fields
                    .set("menuToAppend", UnityYaml::object(0))
                    .set("installTargetMenu", UnityYaml::object(0));
                fields
            });
        self.item(menu, &Item::submenu());
        let varying = self.varying_morphs();
        let mut outfits = Vec::new();
        for (index, dress) in self.dresses.iter().enumerate() {
            let toggle = self.prefab.add_child(Some(menu), &dress.name);
            self.item(toggle, &Item::outfit(index, self.first));
            let shown: Vec<PartRef> = dress.base.shown.difference(&always).cloned().collect();
            let mut toggled = self.parts(&shown, true);
            self.shape(toggle, &dress.base.morphs, &varying);
            self.paint(toggle, index, slots);
            let cuts = dress
                .base
                .hidden
                .iter()
                .filter(|(place, _)| dress.base.shown.contains(place));
            self.cut(toggle, cuts);
            outfits.push((toggle, std::mem::take(&mut toggled)));
        }

        let loose = self.dresses.iter().any(|dress| !dress.effects.is_empty());
        if loose {
            self.optional_parts(menu, &mut outfits, &varying);
        }
        for (toggle, toggled) in outfits {
            self.toggle(toggle, toggled);
        }
    }

    fn optional_parts(
        &mut self,
        menu: Added,
        outfits: &mut [(Added, Vec<UnityYaml>)],
        varying: &BTreeSet<ElementRef>,
    ) {
        let submenu = self.prefab.add_child(Some(menu), PARTS);
        self.item(submenu, &Item::submenu());
        let loose: BTreeSet<&PartRef> = self
            .dresses
            .iter()
            .flat_map(|dress| dress.effects.keys())
            .collect();
        for place in &loose {
            let name = self.part_name(place);
            let switch = self.prefab.add_child(Some(submenu), &name);
            self.item(switch, &Item::part(place));
        }
        let effects = self.prefab.add_child(None, EFFECTS);
        for (index, dress) in self.dresses.iter().enumerate() {
            if dress.effects.is_empty() {
                continue;
            }
            let worn = self.prefab.add_child(Some(effects), &dress.name);
            self.prefab.set_active(worn, index == self.first);
            let path = self.prefab.path_of(worn).to_owned();
            let object = self.prefab.object_of(worn);
            outfits[index].1.push(toggled(&path, object, true));
            for (place, state) in &dress.alone {
                if state.shown.contains(place) {
                    let name = self.part_name(place);
                    let switch = self.prefab.add_child(Some(worn), &name);
                    self.item(switch, &Item::part(place));
                    let parts = self.parts(std::slice::from_ref(place), true);
                    self.toggle(switch, parts);
                }
            }
            for (layer, places) in layered(dress).into_iter().enumerate() {
                for (place, morphs) in places {
                    let effect = &dress.effects[&place];
                    let name = format!("{} covers {}", self.part_name(&place), layer + 1);
                    let holder = self.prefab.add_child(Some(worn), &name);
                    self.item(holder, &Item::part(&place));
                    self.shape(holder, &morphs, varying);
                    if layer == 0 {
                        let gone: Vec<PartRef> = effect.gone.iter().cloned().collect();
                        let parts = self.parts(&gone, false);
                        self.toggle(holder, parts);
                        self.cut(holder, &effect.cuts);
                    }
                }
            }
        }
    }

    fn part_name(&self, place: &PartRef) -> String {
        match self.avatar.built.parts.get(place) {
            Some(shown) => self.avatar.built.model.node(shown.node).name.clone(),
            None => place.part.to_string(),
        }
    }

    fn reference(&mut self, place: &PartRef) -> Option<UnityYaml> {
        let shown = self.avatar.built.parts.get(place)?;
        let path = self.avatar.path(shown.node);
        let object = self.prefab.borrow(ModelObject::GameObject, path);
        Some(reference(path.trim_start_matches('/'), object))
    }

    fn parts(&mut self, places: &[PartRef], is_active: bool) -> Vec<UnityYaml> {
        let mut listed = Vec::new();
        for place in places {
            if let Some(part) = self.reference(place) {
                listed.push(UnityYaml::fields([
                    ("Object", part),
                    ("Active", is_active.into()),
                ]));
            }
            if let Some(&held) = self.dynamics.get(place) {
                let path = self.prefab.path_of(held).to_owned();
                let object = self.prefab.object_of(held);
                listed.push(toggled(&path, object, is_active));
            }
        }
        listed
    }

    fn toggle(&mut self, holder: Added, objects: Vec<UnityYaml>) {
        if objects.is_empty() {
            return;
        }
        let mut fields = Record::default();
        fields
            .set("m_inverted", 0)
            .set("m_objects", UnityYaml::Items(objects));
        self.prefab
            .add_component(Holder::Added(holder), Script::ObjectToggle, fields);
    }

    fn varying_morphs(&self) -> BTreeSet<ElementRef> {
        let mut values: BTreeMap<&ElementRef, Vec<f32>> = BTreeMap::new();
        for dress in self.dresses {
            let raised = dress.effects.values().map(|effect| &effect.morphs);
            for (morph, value) in std::iter::once(&dress.base.morphs).chain(raised).flatten() {
                values.entry(morph).or_default().push(*value);
            }
        }
        values
            .into_iter()
            .filter(|(_, values)| values.iter().any(|value| *value != values[0]))
            .map(|(morph, _)| morph.clone())
            .collect()
    }

    fn shape(
        &mut self,
        holder: Added,
        morphs: &BTreeMap<ElementRef, f32>,
        varying: &BTreeSet<ElementRef>,
    ) {
        let mut shapes = Vec::new();
        for (morph, &value) in morphs {
            if !varying.contains(morph) {
                continue;
            }
            let Scope::Part(place) = &morph.scope else {
                continue;
            };
            let name = self.avatar.built.parts.get(place).and_then(|shown| {
                let index = shown.morphs.get(&morph.key)?;
                self.avatar.morph_name(shown.node, *index)
            });
            let Some(name) = name.map(str::to_owned) else {
                continue;
            };
            let Some(part) = self.reference(place) else {
                continue;
            };
            shapes.push(UnityYaml::fields([
                ("Object", part),
                ("ShapeName", name.into()),
                ("ChangeType", SET_SHAPE.into()),
                ("Value", (value * PERCENT).into()),
            ]));
        }
        if shapes.is_empty() {
            return;
        }
        let mut fields = Record::default();
        fields
            .set("m_inverted", 0)
            .set("m_shapes", UnityYaml::Items(shapes))
            .set("m_threshold", 0.01);
        self.prefab
            .add_component(Holder::Added(holder), Script::ShapeChanger, fields);
    }

    fn changing_materials(&self) -> Slots {
        let mut slots = Slots::new();
        for (place, worn) in &self.avatar.built.resolved.parts {
            for (slot, own) in &worn.materials {
                let painted: Vec<ElementRef> = self
                    .dresses
                    .iter()
                    .map(|dress| {
                        let worn = dress.whole.parts.get(place);
                        let material = worn.and_then(|worn| worn.materials.get(slot));
                        material.unwrap_or(own).clone()
                    })
                    .collect();
                if painted.iter().any(|material| material != own) {
                    slots.insert(place.element(slot.clone()), painted);
                }
            }
        }
        slots
    }

    fn paint(&mut self, holder: Added, dress: usize, slots: &Slots) {
        let mut painted = Vec::new();
        for (slot, materials) in slots {
            let Scope::Part(place) = &slot.scope else {
                continue;
            };
            let index = self
                .avatar
                .built
                .parts
                .get(place)
                .and_then(|shown| shown.slots.iter().position(|held| *held == slot.key));
            let material = self.materials.get(&materials[dress]).cloned();
            if let (Some(index), Some(material)) = (index, material)
                && let Some(part) = self.reference(place)
            {
                painted.push(UnityYaml::fields([
                    ("Object", part),
                    ("Material", material),
                    ("MaterialIndex", (index as i32).into()),
                ]));
            }
        }
        if painted.is_empty() {
            return;
        }
        let mut fields = Record::default();
        fields
            .set("m_inverted", 0)
            .set("m_objects", UnityYaml::Items(painted));
        self.prefab
            .add_component(Holder::Added(holder), Script::MaterialSetter, fields);
    }

    fn cut<'f>(
        &mut self,
        holder: Added,
        cuts: impl IntoIterator<Item = (&'f PartRef, &'f Vec<u32>)>,
    ) {
        for (place, hidden) in cuts {
            let Some(cells) = self.cutting.cells(place, hidden).map(<[u32]>::to_vec) else {
                continue;
            };
            let Some(channel) = self
                .document
                .part(place)
                .map(|part| part.mesh.uv_maps.len())
                .filter(|channel| *channel < UV_CHANNELS)
            else {
                continue;
            };
            let Some(part) = self.reference(place) else {
                continue;
            };
            let name = format!("Hide {}", self.part_name(place));
            let cutter = self.prefab.add_child(Some(holder), &name);
            let mut fields = Record::default();
            fields
                .set("m_inverted", 0)
                .set("m_object", part)
                .set("m_multiMode", VERTEX_UNION);
            self.prefab
                .add_component(Holder::Added(cutter), Script::MeshCutter, fields);
            for cell in cells {
                let mut fields = Record::default();
                fields
                    .set("m_uvChannel", channel as i32)
                    .set("m_useUMin", 1)
                    .set("m_uMinInclusive", 1)
                    .set("m_uMin", cell as f32)
                    .set("m_useUMax", 1)
                    .set("m_uMaxInclusive", 0)
                    .set("m_uMax", cell as f32 + 1.0)
                    .set("m_useVMin", 0)
                    .set("m_vMinInclusive", 0)
                    .set("m_vMin", 0.0)
                    .set("m_useVMax", 0)
                    .set("m_vMaxInclusive", 0)
                    .set("m_vMax", 1.0)
                    .set("m_invert", 0)
                    .set("m_selectionMode", ANY_VERTEX);
                self.prefab
                    .add_component(Holder::Added(cutter), Script::UvTileFilter, fields);
            }
        }
    }

    fn item(&mut self, holder: Added, item: &Item) {
        let parameter = UnityYaml::fields([("name", item.parameter.as_str().into())]);
        let mut control = Record::default();
        control
            .set("name", "")
            .set("icon", UnityYaml::object(0))
            .set("type", item.kind)
            .set("parameter", parameter)
            .set("value", item.value)
            .set("style", 0)
            .set("subMenu", UnityYaml::object(0))
            .set("subParameters", UnityYaml::Items(Vec::new()))
            .set("labels", UnityYaml::Items(Vec::new()));
        let mut fields = Record::default();
        fields
            .set("Control", control.into_yaml())
            .set("MenuSource", FROM_CHILDREN)
            .set("menuSource_otherObjectChildren", UnityYaml::object(0))
            .set("isSynced", 1)
            .set("isSaved", 1)
            .set("isDefault", item.is_default)
            .set("automaticValue", 0)
            .set("label", "");
        self.prefab
            .add_component(Holder::Added(holder), Script::MenuItem, fields);
    }
}

struct Item {
    kind: i32,
    parameter: String,
    value: f32,
    is_default: bool,
}

impl Item {
    fn submenu() -> Item {
        Item {
            kind: SUBMENU,
            parameter: String::new(),
            value: 1.0,
            is_default: false,
        }
    }

    fn outfit(index: usize, first: usize) -> Item {
        Item {
            kind: TOGGLE,
            parameter: OUTFIT_PARAMETER.to_owned(),
            value: index as f32,
            is_default: index == first,
        }
    }

    fn part(place: &PartRef) -> Item {
        Item {
            kind: TOGGLE,
            parameter: format!("{PART_PARAMETER}/{place}"),
            value: 1.0,
            is_default: true,
        }
    }
}

fn reference(path: &str, object: UnityYaml) -> UnityYaml {
    UnityYaml::fields([("referencePath", path.into()), ("targetObject", object)])
}

fn toggled(path: &str, object: UnityYaml, is_active: bool) -> UnityYaml {
    UnityYaml::fields([
        ("Object", reference(path, object)),
        ("Active", is_active.into()),
    ])
}

fn layered(dress: &Dress) -> Vec<BTreeMap<PartRef, BTreeMap<ElementRef, f32>>> {
    let mut raised: BTreeMap<&ElementRef, Vec<(f32, &PartRef)>> = BTreeMap::new();
    let mut first = BTreeMap::new();
    for (place, effect) in &dress.effects {
        for (morph, value) in &effect.morphs {
            raised.entry(morph).or_default().push((*value, place));
        }
        if !effect.gone.is_empty() || !effect.cuts.is_empty() {
            first.insert(place.clone(), BTreeMap::new());
        }
    }
    let mut layers = vec![first];
    for (morph, mut values) in raised {
        values.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        for (layer, (value, place)) in values.into_iter().enumerate() {
            if layers.len() <= layer {
                layers.push(BTreeMap::new());
            }
            layers[layer]
                .entry(place.clone())
                .or_insert_with(BTreeMap::new)
                .insert(morph.clone(), value);
        }
    }
    layers
}
