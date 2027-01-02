use std::collections::HashMap;
use std::sync::{Arc, Weak};

use rikka_nt_motion::Quantity;
use rikka_sync::RwLock;

use super::animation::{self, Moment};
use super::messenger::{Ending, Message};
use super::resources::{Node, Resource, kind, target_of};

pub(super) type News = (u32, Message);

#[derive(Debug)]
struct Watched {
    resource: Weak<RwLock<Resource>>,
    callback: u32,
    is_running: bool,
    told: HashMap<u32, Quantity>,
}

#[derive(Debug, Default)]
pub(super) struct Watch(Vec<Watched>);

impl Watch {
    pub(super) fn add(&mut self, resource: &Node, callback: u32) {
        self.0
            .retain(|known| !std::ptr::eq(known.resource.as_ptr(), Arc::as_ptr(resource)));
        self.0.push(Watched {
            resource: Arc::downgrade(resource),
            callback,
            is_running: false,
            told: HashMap::new(),
        });
    }

    pub(super) fn expect_end_of(&mut self, animation: &Node) {
        let watched = self
            .0
            .iter_mut()
            .find(|known| std::ptr::eq(known.resource.as_ptr(), Arc::as_ptr(animation)));
        if let Some(watched) = watched {
            watched.is_running = true;
        }
    }

    pub(super) fn news(&mut self, moment: &Moment) -> Vec<News> {
        self.0.retain(|watched| watched.resource.strong_count() > 0);
        self.0
            .iter_mut()
            .flat_map(|watched| {
                let mut found = watched.changes(moment);
                found.extend(watched.look(moment));
                found.into_iter().map(|message| (watched.callback, message))
            })
            .collect()
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

impl Watched {
    fn changes(&mut self, moment: &Moment) -> Vec<Message> {
        let Some(resource) = self.resource.upgrade() else {
            return Vec::new();
        };
        let resource = resource.read();
        let wanted = resource.told;
        self.told.retain(|property, _| wanted & 1 << property != 0);
        let untouched = Resource {
            kind: resource.kind,
            ..Resource::default()
        };
        (0..u32::BITS)
            .filter(|property| wanted & 1 << property != 0)
            .filter_map(|property| {
                let own = Moment::at(moment.now());
                let kind = resource.kind_of(property)?;
                let value = resource.quantity(property, kind, &own)?;
                if own.is_moving() {
                    moment.goes_on();
                }
                let before = self.told.insert(property, value);
                let before = before.or_else(|| untouched.quantity(property, kind, moment));
                (before != Some(value)).then(|| Message::property_changed(property, &value))
            })
            .collect()
    }

    fn look(&mut self, moment: &Moment) -> Option<Message> {
        let animation = self.resource.upgrade()?;
        if animation.read().kind == kind::EFFECT_TEMPLATE {
            let is_ready = animation.read().effects.is_some() && !self.is_running;
            self.is_running |= is_ready;
            return is_ready.then(Message::effects_ready);
        }
        let (target, property) = target_of(&animation.read())?;
        let kind = animation::kind_of(&animation.read())?;
        let target = target.read();
        let is_bound = target
            .animations
            .iter()
            .any(|(_, bound)| Arc::ptr_eq(bound, &animation));
        let is_known = |is_running: &mut bool| std::mem::replace(is_running, false);
        if !is_bound {
            let ending = is_known(&mut self.is_running).then_some(Ending::Stopped)?;
            let value = target.quantity(property, kind, moment)?;
            return Some(Message::animation_ended(ending, &value));
        }
        let own = Moment::at(moment.now());
        let value = target.quantity(property, kind, &own)?;
        if animation::has_ended(&animation.read()) {
            let ending = is_known(&mut self.is_running).then_some(Ending::Completed)?;
            return Some(Message::animation_ended(ending, &value));
        }
        self.is_running = true;
        if own.is_moving() && animation::ends(&animation.read()) {
            moment.goes_on();
        }
        None
    }
}
