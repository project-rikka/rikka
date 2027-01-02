use std::collections::HashMap;
use std::sync::{Arc, Weak};

use rikka_nt_motion::{Channels, Kind, Quantity};
use rikka_sync::RwLock;

use super::animation::{self, Moment};
use super::batch::{Command, Value};
use super::news::{News, Watch};
use super::resources::{
    Node, Property, Resource, SharedNode, binding, elements, kind, target_of, visual,
};
use super::tracker::{Request, Trackers};
use super::{hits, stage, walk};

#[derive(Debug, Default)]
pub(super) struct Scene {
    resources: HashMap<u32, Node>,
    tagged: Vec<(Weak<RwLock<Resource>>, u64)>,
    rooms: HashMap<u64, [u32; 2]>,
    watch: Watch,
    trackers: Trackers,
}

impl Scene {
    pub(super) fn change(&mut self, commands: Vec<Command>, now: i64) -> Vec<u64> {
        let mut told_anew = Vec::new();
        for command in commands {
            tracing::trace!(?command, "command for visuals");
            if let Command::Set {
                resource, property, ..
            } = &command
                && let Some(node) = self.resources.get(resource)
                && Resource::is_shared(node.read().kind, *property)
                && !told_anew.iter().any(|known| Arc::ptr_eq(known, node))
            {
                told_anew.push(node.clone());
            }
            self.apply(command, now);
        }
        for node in told_anew {
            node.write().read_shared();
        }
        let is_gone = |(resource, _): &mut (Weak<_>, u64)| resource.strong_count() == 0;
        self.tagged
            .extract_if(.., is_gone)
            .map(|(_, tag)| tag)
            .collect()
    }

    pub(super) fn node(&self, number: u32) -> Option<Node> {
        self.resources.get(&number).cloned()
    }

    fn insert(&mut self, number: u32, resource: Resource) {
        self.resources
            .insert(number, Arc::new(RwLock::new(resource)));
    }

    fn apply(&mut self, command: Command, now: i64) {
        match command {
            Command::Create { resource, node } => {
                node.write().made = now;
                if node.read().kind == kind::TRACKER {
                    self.trackers.add(&node);
                }
                self.resources.insert(resource, node);
            }
            Command::Open {
                resource,
                kind,
                object,
            } => {
                if let Some(shared) = object.downcast::<SharedNode>() {
                    self.resources.insert(resource, shared.0.clone());
                    return;
                }
                self.insert(
                    resource,
                    Resource {
                        kind,
                        object: Some(object),
                        ..Resource::default()
                    },
                );
            }
            Command::Release { resource } => {
                self.resources.remove(&resource);
            }
            Command::Set {
                resource,
                property,
                value,
            } => {
                if let Some(resource) = self.node(resource) {
                    if resource.read().kind == kind::TRACKER
                        && let Some(request) = Request::of(property, &value)
                    {
                        self.trackers.ask(&resource, request);
                    }
                    self.set(&resource, property, value, now);
                }
            }
            Command::AddChild {
                parent,
                child,
                is_above,
                neighbor,
            } => {
                let (Some(parent), Some(child)) = (self.node(parent), self.node(child)) else {
                    return;
                };
                let neighbor = self.node(neighbor);
                add_child(&parent, child, is_above, neighbor.as_ref());
            }
            Command::RemoveChild { parent, child } => {
                let (Some(parent), child) = (self.node(parent), self.node(child)) else {
                    return;
                };
                let children = &mut parent.write().children;
                match child {
                    Some(child) => children.retain(|known| !Arc::ptr_eq(known, &child)),
                    None => children.clear(),
                }
            }
            Command::Tag { resource, tag } => {
                if let Some(resource) = self.node(resource) {
                    self.tagged.push((Arc::downgrade(&resource), tag));
                }
            }
            Command::Watch { resource, callback } => {
                if let Some(resource) = self.node(resource) {
                    if resource.read().kind == kind::TRACKER {
                        self.trackers.watch(&resource, callback);
                    } else {
                        self.watch.add(&resource, callback);
                    }
                }
            }
            Command::Share { .. } | Command::Nothing => {}
        }
    }

    fn set(&mut self, resource: &Node, property: u32, value: Value, now: i64) {
        const TOLD: u32 = 0;
        let kind = resource.read().kind;
        if let Value::Integer(told) = value
            && property == TOLD
            && kind::tells_properties(kind)
        {
            resource.write().told = told as u32;
            return;
        }
        let value = match value {
            Value::Integer(value) => {
                if kind::is_animation(kind) && value != 0 {
                    match property {
                        binding::IS_BOUND => {
                            bind(resource);
                            self.watch.expect_end_of(resource);
                        }
                        binding::IS_BROKEN => unbind(resource, now),
                        _ => {}
                    }
                }
                Some(Property::Integer(value))
            }
            Value::Number(value) => Some(Property::Number(value)),
            Value::Bytes(value) if kind == kind::PROPERTY_SET => {
                set_named(resource, &value);
                return;
            }
            Value::Bytes(value) if kind == kind::TRACKER_BONDS => {
                self.bind_trackers(&value);
                return;
            }
            Value::Bytes(value) => {
                if let Some((first, len)) = elements(kind, property) {
                    let (numbers, _) = value.as_chunks();
                    let properties = &mut resource.write().properties;
                    for (element, number) in (first..).zip(numbers).take(len) {
                        let number = f32::from_le_bytes(*number);
                        properties.insert(element, Property::Number(number));
                    }
                    return;
                }
                Some(Property::Bytes(value))
            }
            Value::Object(object) => object.map(Property::Object),
            Value::Reference(other) | Value::Animation(other) => {
                self.node(other).map(Property::Reference)
            }
            Value::References(others) => {
                let others: Vec<Node> = others
                    .into_iter()
                    .filter_map(|other| self.node(other))
                    .collect();
                if kind == kind::CONTROLLER {
                    animation::control(resource, &others);
                }
                Some(Property::References(others))
            }
        };
        let mut changed = resource.write();
        let properties = &mut changed.properties;
        if kind::is_visual(kind) {
            match property {
                visual::CLIP => _ = properties.remove(&visual::CLIP_AREA),
                visual::CLIP_AREA => _ = properties.remove(&visual::CLIP),
                _ => {}
            }
        }
        match value {
            Some(value) => properties.insert(property, value),
            None => properties.remove(&property),
        };
        drop(changed);
        if kind::is_animation(kind) && property == binding::CHANNELS {
            supersede(resource, now);
        }
    }

    fn bind_trackers(&mut self, bond: &[u8]) {
        let (words, _) = bond.as_chunks();
        let Some(words) = words.first_chunk::<3>() else {
            return;
        };
        let [one, other, parts] = words.map(u32::from_le_bytes);
        if let (Some(one), Some(other)) = (self.node(one), self.node(other)) {
            self.trackers.bind(&one, &other, parts);
        }
    }

    pub(super) fn show(&mut self, moment: &Moment) -> Vec<News> {
        let mut news = self.trackers.step(moment);
        for target in self.resources.values() {
            if let Some(content) = walk::content(&target.read(), moment) {
                tracing::trace!(?content, "visuals of window");
                let window = content.target.window;
                self.rooms.insert(window, content.room);
                stage::set(
                    window,
                    content.target.height,
                    content.items,
                    content.below,
                    content.windows,
                );
            }
        }
        news.extend(self.watch.news(moment));
        news
    }

    pub(super) fn taker_of_input(
        &self,
        window: u64,
        point: [f32; 2],
        moment: &Moment,
    ) -> Option<u64> {
        self.resources
            .values()
            .find_map(|target| hits::taker(&target.read(), window, point, moment))
    }

    pub(super) fn is_outgrown_by(&self, window: u64) -> bool {
        self.rooms
            .get(&window)
            .is_some_and(|room| *room != stage::room_of(window))
    }

    pub(super) fn node_after(&self, resource: u32, waiting: &[Command]) -> Option<Node> {
        let made = waiting.iter().rev().find_map(|command| match command {
            Command::Create {
                resource: made,
                node,
            } if *made == resource => Some(node.clone()),
            _ => None,
        });
        made.or_else(|| self.node(resource))
    }

    pub(super) fn clear(&mut self) {
        self.resources.clear();
        self.rooms.clear();
        self.watch.clear();
        self.trackers.clear();
    }
}

pub(super) fn add_child(parent: &Node, child: Node, is_above: bool, neighbor: Option<&Node>) {
    let children = &mut parent.write().children;
    children.retain(|known| !Arc::ptr_eq(known, &child));
    let place = neighbor.and_then(|neighbor| {
        children
            .iter()
            .position(|known| Arc::ptr_eq(known, neighbor))
    });
    let index = match (place, is_above) {
        (Some(place), true) => place + 1,
        (Some(place), false) => place,
        (None, true) => 0,
        (None, false) => children.len(),
    };
    children.insert(index, child);
}

fn set_named(set: &Node, bytes: &[u8]) {
    const HEADER_LEN: usize = 12;
    let Some((header, value)) = bytes.split_at_checked(HEADER_LEN) else {
        return;
    };
    let (words, _) = header.as_chunks();
    let [number, _, kind] = [0, 1, 2].map(|index| u32::from_le_bytes(words[index]));
    let Some(kind) = Kind::of(kind) else {
        return;
    };
    let value = Property::Quantity(Quantity::read(kind, value));
    set.write().properties.insert(number, value);
}

fn bind(animation: &Node) {
    let Some((target, property)) = target_of(&animation.read()) else {
        return;
    };
    let animations = &mut target.write().animations;
    animations.retain(|(_, bound)| !Arc::ptr_eq(bound, animation));
    animations.push((property, animation.clone()));
}

fn supersede(animation: &Node, now: i64) {
    let Some((target, property)) = target_of(&animation.read()) else {
        return;
    };
    let own = animation::channels(&animation.read());
    let replaced: Vec<Node> = target
        .read()
        .animations
        .iter()
        .filter(|(bound, other)| {
            let meets = |(own, other): (Channels, Channels)| own.overlaps(other);
            let others = animation::channels(&other.read());
            *bound == property
                && !Arc::ptr_eq(other, animation)
                && own.zip(others).is_none_or(meets)
        })
        .map(|(_, other)| other.clone())
        .collect();
    for other in replaced {
        unbind(&other, now);
    }
}

fn unbind(animation: &Node, now: i64) {
    let Some((target, property)) = target_of(&animation.read()) else {
        return;
    };
    let is_own = |(_, other): &(u32, Node)| Arc::ptr_eq(other, animation);
    let left = {
        let target = target.read();
        if !target.animations.iter().any(is_own) {
            return;
        }
        let kind = animation
            .read()
            .integer(0)
            .and_then(|kind| Kind::of(kind as u32));
        let len = elements(target.kind, property)
            .map(|(_, len)| len)
            .or_else(|| whole_len(&target, property))
            .or(kind.map(Kind::part_count))
            .unwrap_or(1);
        let moment = Moment::at(now);
        let mut parts = target
            .quantity_without_motion(property, len, &moment)
            .parts()
            .to_vec();
        animation::left_behind(animation, &mut parts, &moment);
        parts
    };
    let mut target = target.write();
    target.animations.retain(|bound| !is_own(bound));
    if let Some((first, _)) = elements(target.kind, property) {
        for (element, part) in (first..).zip(left) {
            target.properties.insert(element, Property::Number(part));
        }
        return;
    }
    let value = match left[..] {
        [number] => Property::Number(number),
        _ => Property::Quantity(Quantity::new(Kind::of_len(left.len()), &left)),
    };
    target.properties.insert(property, value);
}

fn whole_len(target: &Resource, property: u32) -> Option<usize> {
    match target.properties.get(&property)? {
        Property::Quantity(quantity) => Some(quantity.parts().len()),
        Property::Bytes(bytes) => Some(bytes.len() / size_of::<f32>()),
        Property::Number(_) => Some(1),
        _ => None,
    }
}
