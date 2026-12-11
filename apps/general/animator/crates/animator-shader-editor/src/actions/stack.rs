use std::collections::BTreeSet;

use animator_effects::{Card, Recipe};
use animator_look::world::{
    Choice, LIGHT_ANCHOR, LIGHT_KIND, LIGHT_PITCH, LIGHT_POSITION, LIGHT_YAW, LightAnchor,
    LightKind,
};
use animator_look::{GraphRef, Look, LookEdit, LookValue, Name, Slot, SlotEdit, material_key_text};
use rikka_app::prelude::*;
use rikka_shader_graph::{Graph, GraphKind, Library, NodeId, Scope, SocketValue};

use crate::actions::slots::{assigning, users};
use crate::state::Adding;
use crate::traits::Workshop;

const STACK_BASE: &str = "Look";
const LIGHT_RECIPE: &str = "light";

pub(crate) fn class_of(class: Option<&'static str>) -> &'static str {
    class.unwrap_or("other")
}

fn slot_using<'l>(look: &'l Look, figure: Name, index: u32, key: &str) -> Option<&'l Slot> {
    look.slots
        .slot(figure, index)
        .filter(|slot| slot.material.as_deref() == Some(key))
}

fn same_recipe(a: Option<&'static Recipe>, b: Option<&'static Recipe>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl dyn Workshop + '_ {
    pub(crate) fn show_details(&mut self, open: bool) {
        self.shader_mut().details = open;
    }

    fn edit_stack<T>(
        &mut self,
        edit: impl FnOnce(&mut Graph, &Library) -> animator_effects::Result<T>,
    ) -> Option<(T, Option<LookEdit>)> {
        let at = self.shader().graph()?;
        match self.workbench().replace(self.look(), &at, edit) {
            Ok((value, edit)) => {
                let unchanged = match (&edit, self.look().graph(&at)) {
                    (LookEdit::Replace { with, .. }, Some(held)) => **with == **held,
                    _ => false,
                };
                Some((value, (!unchanged).then_some(edit)))
            }
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }

    fn change_stack<T>(
        &mut self,
        edit: impl FnOnce(&mut Graph, &Library) -> animator_effects::Result<T>,
    ) -> Option<T> {
        self.preview_effect(None);
        let (value, edit) = self.edit_stack(edit)?;
        if let Some(edit) = edit {
            motion::reshape();
            if !self.apply_look(edit, None) {
                return None;
            }
        }
        Some(value)
    }

    pub(crate) fn open_adding(&mut self) {
        self.shader_mut().adding = Some(Adding {
            family: None,
            query: TextDocument::new(""),
            previewing: None,
        });
    }

    pub(crate) fn close_adding(&mut self) {
        self.preview_effect(None);
        self.shader_mut().adding = None;
    }

    pub(crate) fn filter_adding(&mut self, family: Option<animator_effects::Family>) {
        if let Some(adding) = self.shader_mut().adding.as_mut() {
            adding.family = family;
        }
    }

    pub(crate) fn add_effect(&mut self, recipe: &'static Recipe) {
        self.close_adding();
        if let Some(node) =
            self.change_stack(|graph, library| animator_effects::add(graph, library, recipe))
        {
            self.point_at(node);
        }
    }

    pub(crate) fn add_light(&mut self, kind: LightKind) {
        let Some(recipe) = animator_effects::recipe(GraphKind::World, LIGHT_RECIPE) else {
            return;
        };
        let placement = self.fresh_light();
        self.close_adding();
        self.shader_mut().show(GraphRef::World);
        let sockets = [
            (LIGHT_KIND, SocketValue::from(kind.index() as f32)),
            (
                LIGHT_ANCHOR,
                SocketValue::from(LightAnchor::Placed.index() as f32),
            ),
            (
                LIGHT_POSITION,
                SocketValue::from(placement.position.to_array()),
            ),
            (LIGHT_YAW, SocketValue::from(placement.aim.yaw)),
            (LIGHT_PITCH, SocketValue::from(placement.aim.pitch)),
        ];
        let added = self.change_stack(|graph, library| {
            let node = animator_effects::add(graph, library, recipe)?;
            for (port, value) in sockets {
                graph
                    .edit(library, Scope::Main)
                    .set_input(node, port, Some(value))?;
            }
            Ok(node)
        });
        if let Some(node) = added {
            self.select_node(node);
        }
    }

    pub(crate) fn preview_effect(&mut self, recipe: Option<&'static Recipe>) {
        let Some(adding) = self.shader_mut().adding.as_mut() else {
            return;
        };
        if same_recipe(adding.previewing, recipe) {
            return;
        }
        adding.previewing = recipe;
        let Some(recipe) = recipe else {
            self.preview_look(None);
            return;
        };
        let Some((_, Some(edit))) =
            self.edit_stack(|graph, library| animator_effects::add(graph, library, recipe))
        else {
            return;
        };
        let edit = match edit {
            LookEdit::Replace {
                graph: GraphRef::Material(key),
                with,
            } => self.previewed_material(&key, with),
            edit => edit,
        };
        self.preview_look(Some(edit));
    }

    fn previewed_material(&self, key: &str, with: std::sync::Arc<Graph>) -> LookEdit {
        let look = self.look();
        let preview = self
            .workbench()
            .fresh_material(look, &format!("{key} preview"));
        let reassign = look
            .slots
            .using(key)
            .map(|(figure, material, slot)| SlotEdit::Replace {
                figure,
                material,
                slot: Some(Slot {
                    material: Some(preview.clone()),
                    ..slot.clone()
                }),
            })
            .collect();
        LookEdit::Batch(vec![
            LookEdit::InsertMaterial {
                key: preview,
                graph: with,
            },
            LookEdit::Slots(SlotEdit::Batch(reassign)),
        ])
    }

    pub(crate) fn switch_card(&mut self, node: NodeId, on: bool) {
        self.change_stack(|graph, library| animator_effects::set_on(graph, library, node, on));
    }

    pub(crate) fn remove_card(&mut self, node: NodeId) {
        if self
            .change_stack(|graph, library| animator_effects::remove(graph, library, node))
            .is_some()
        {
            self.forget_missing();
        }
    }

    pub(crate) fn duplicate_card(&mut self, node: NodeId) {
        if let Some(copy) =
            self.change_stack(|graph, library| animator_effects::duplicate(graph, library, node))
        {
            self.point_at(copy);
        }
    }

    pub(crate) fn move_card(&mut self, node: NodeId, before: Option<NodeId>) {
        self.change_stack(|graph, library| {
            animator_effects::move_before(graph, library, node, before)
        });
    }

    pub(crate) fn reset_card(&mut self, node: NodeId) {
        self.change_stack(|graph, library| {
            let ports: Vec<String> = graph
                .body()
                .node(node)
                .map(|held| held.inputs.keys().cloned().collect())
                .unwrap_or_default();
            for port in ports {
                graph
                    .edit(library, Scope::Main)
                    .set_input(node, &port, None)?;
            }
            Ok(())
        });
    }

    pub(crate) fn toggle_unfolded(&mut self, node: NodeId) {
        let Some(at) = self.shader().graph() else {
            return;
        };
        let unfolded = &mut self.shader_mut().unfolded;
        let key = (at, node);
        if !unfolded.remove(&key) {
            unfolded.insert(key);
        }
    }

    pub(crate) fn card_parts(&self, card: &Card) -> Option<(Name, Vec<(&'static str, bool)>)> {
        let figure = self.slot_figure()?;
        let GraphRef::Material(key) = self.shader().graph()? else {
            return None;
        };
        let look = self.look();
        let presence = card.presence.as_deref().map(Name::new);
        let mut parts: Vec<(&'static str, bool)> = Vec::new();
        for material in &figure.materials {
            let Some(slot) = slot_using(look, figure.name, material.index, &key) else {
                continue;
            };
            let present = presence.is_none_or(|parameter| {
                slot.values.get(&parameter) != Some(&LookValue::Bool(false))
            });
            let class = class_of(material.class);
            match parts.iter_mut().find(|(held, _)| *held == class) {
                Some((_, shown)) => *shown |= present,
                None => parts.push((class, present)),
            }
        }
        (!parts.is_empty()).then_some((figure.name, parts))
    }

    pub(crate) fn set_parts(&mut self, node: NodeId, chosen: BTreeSet<&'static str>) {
        self.preview_effect(None);
        let Some(figure) = self.slot_figure() else {
            return;
        };
        let Some(GraphRef::Material(key)) = self.shader().graph() else {
            return;
        };
        let Some((parameter, replace)) =
            self.edit_stack(|graph, library| animator_effects::presence(graph, library, node))
        else {
            return;
        };
        let name = Name::new(&parameter);
        let look = self.look();
        let slots = figure
            .materials
            .iter()
            .filter_map(|material| {
                let mut slot = slot_using(look, figure.name, material.index, &key)?.clone();
                let changed = match chosen.contains(class_of(material.class)) {
                    true => slot.values.remove(&name).is_some(),
                    false => {
                        slot.values.insert(name, LookValue::Bool(false))
                            != Some(LookValue::Bool(false))
                    }
                };
                changed.then_some(SlotEdit::Replace {
                    figure: figure.name,
                    material: material.index,
                    slot: Some(slot),
                })
            })
            .collect::<Vec<_>>();
        let mut edits: Vec<LookEdit> = replace.into_iter().collect();
        if !slots.is_empty() {
            edits.push(LookEdit::Slots(SlotEdit::Batch(slots)));
        }
        if !edits.is_empty() {
            self.apply_look(LookEdit::Batch(edits), None);
        }
    }

    pub(crate) fn start_stack(&mut self) {
        self.close_adding();
        let graph = match animator_effects::new_material(self.library()) {
            Ok(graph) => graph,
            Err(error) => return self.fail(error),
        };
        let figure = self.slot_figure();
        let named = figure
            .as_ref()
            .map(|figure| material_key_text(&figure.name))
            .unwrap_or_default();
        let base = match named.as_str() {
            "" => STACK_BASE.to_owned(),
            named => format!("{named} {STACK_BASE}"),
        };
        let (key, insert) = match self.workbench().add_material(self.look(), &base, graph) {
            Ok(added) => added,
            Err(error) => return self.fail(error),
        };
        let mut edits = vec![insert];
        if let Some(figure) = figure {
            let assign = assigning(self.look(), figure.name, &figure.indices(), Some(&key));
            edits.push(LookEdit::Slots(assign));
        }
        if self.apply_look(LookEdit::Batch(edits), None) {
            self.show_material(key);
        }
    }

    pub(crate) fn use_for_figure(&mut self) {
        let (Some(figure), Some(GraphRef::Material(key))) =
            (self.slot_figure(), self.shader().graph())
        else {
            return;
        };
        let edit = assigning(self.look(), figure.name, &figure.indices(), Some(&key));
        self.apply_look(LookEdit::Slots(edit), None);
    }

    pub(crate) fn figure_uses_shown(&self) -> Option<bool> {
        let figure = self.slot_figure()?;
        let GraphRef::Material(key) = self.shader().graph()? else {
            return None;
        };
        let look = self.look();
        Some(
            figure
                .materials
                .iter()
                .all(|material| slot_using(look, figure.name, material.index, &key).is_some()),
        )
    }

    pub(crate) fn material_users(&self) -> usize {
        match self.shader().graph() {
            Some(GraphRef::Material(key)) => users(self.look(), &key),
            _ => 0,
        }
    }
}
