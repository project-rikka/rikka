use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use rikka_nt_http::{Prefix, Url};
use rikka_nt_shared::{Mutex, Private, is_leaving};

use crate::code;
use crate::listening::Port;
use crate::queue::Queue;

#[derive(Debug)]
struct Group {
    session: u64,
    queue: Option<u64>,
    is_enabled: bool,
    prefixes: Vec<(Prefix, u64)>,
}

#[derive(Debug, Default)]
struct Routes {
    last: u64,
    sessions: Vec<u64>,
    groups: HashMap<u64, Group>,
    queues: HashMap<u64, Arc<Queue>>,
    ports: HashMap<u16, Port>,
}

static ROUTES: Mutex<Option<Routes>> = Mutex::new(None);

fn with<T>(change: impl FnOnce(&mut Routes) -> T) -> T {
    change(ROUTES.lock().get_or_insert_default())
}

impl Routes {
    fn next(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn group(&mut self, number: u64) -> Result<&mut Group, u32> {
        self.groups.get_mut(&number).ok_or(code::INVALID_PARAMETER)
    }

    fn leave_port(&mut self, prefix: &Prefix) {
        if !prefix.is_secure
            && let Entry::Occupied(mut port) = self.ports.entry(prefix.port)
            && port.get_mut().leave()
        {
            port.remove();
        }
    }

    fn close_group(&mut self, number: u64) -> Result<(), u32> {
        let group = self.groups.remove(&number);
        for (prefix, _) in group.ok_or(code::INVALID_PARAMETER)?.prefixes {
            self.leave_port(&prefix);
        }
        Ok(())
    }

    fn add(&mut self, group: u64, prefix: Prefix, context: u64) -> Result<(), u32> {
        self.group(group)?;
        let mut taken = self.groups.values().flat_map(|group| &group.prefixes);
        if taken.any(|(other, _)| *other == prefix) {
            return Err(code::ALREADY_EXISTS);
        }
        if prefix.is_secure {
            tracing::warn!(port = prefix.port, "no certificates to listen with");
        } else {
            let heard = match self.ports.entry(prefix.port) {
                Entry::Occupied(mut port) => port.get_mut().share(prefix.is_local()),
                Entry::Vacant(place) => Port::open(prefix.port, prefix.is_local()).map(|port| {
                    place.insert(port);
                }),
            };
            heard.map_err(|error| {
                tracing::warn!(port = prefix.port, "failed to listen: {error}");
                code::of_listening(&error)
            })?;
        }
        self.group(group)?.prefixes.push((prefix, context));
        Ok(())
    }
}

fn prefix_of(text: &str) -> Result<Prefix, u32> {
    Prefix::parse(text)
        .filter(|prefix| prefix.port != 0)
        .ok_or(code::INVALID_PARAMETER)
}

pub(crate) fn find(url: &Url, arrived_at: u16) -> Option<(Arc<Queue>, u64)> {
    with(|routes| {
        let groups = routes.groups.values().filter(|group| group.is_enabled);
        let fitting = groups.filter_map(|group| {
            let queue = routes.queues.get(&group.queue?)?;
            let prefixes = group.prefixes.iter();
            let ranked = prefixes.filter(|(prefix, _)| !prefix.is_secure);
            let ranked = ranked
                .filter_map(|(prefix, context)| Some((prefix.rank(url, arrived_at)?, *context)));
            let (rank, context) = ranked.max_by_key(|(rank, _)| *rank)?;
            Some((rank, queue, context))
        });
        let (_, queue, context) = fitting.max_by_key(|(rank, ..)| *rank)?;
        Some((queue.clone(), context))
    })
}

pub(crate) fn open_queue() -> u64 {
    with(|routes| {
        let number = routes.next();
        routes.queues.insert(number, Arc::default());
        number
    })
}

pub(crate) fn queue(number: u64) -> Option<Arc<Queue>> {
    with(|routes| routes.queues.get(&number).cloned())
}

pub(crate) fn close_queue(number: u64) {
    if is_leaving() {
        return;
    }
    let _private = Private::enter();
    let queue = with(|routes| {
        let _ = routes.close_group(number);
        for group in routes.groups.values_mut() {
            group.queue = group.queue.filter(|queue| *queue != number);
        }
        routes.queues.remove(&number)
    });
    if let Some(queue) = queue {
        queue.close();
    }
}

pub(crate) fn open_session() -> u64 {
    with(|routes| {
        let number = routes.next();
        routes.sessions.push(number);
        number
    })
}

pub(crate) fn has_session(number: u64) -> bool {
    with(|routes| routes.sessions.contains(&number))
}

pub(crate) fn close_session(number: u64) -> Result<(), u32> {
    with(|routes| {
        let place = routes.sessions.iter().position(|known| *known == number);
        routes
            .sessions
            .swap_remove(place.ok_or(code::INVALID_PARAMETER)?);
        let groups = routes.groups.iter();
        let own: Vec<_> = groups
            .filter(|(_, group)| group.session == number)
            .map(|(group, _)| *group)
            .collect();
        own.into_iter()
            .try_for_each(|group| routes.close_group(group))
    })
}

pub(crate) fn open_group(session: u64) -> Result<u64, u32> {
    with(|routes| {
        if !routes.sessions.contains(&session) {
            return Err(code::INVALID_PARAMETER);
        }
        let number = routes.next();
        let group = Group {
            session,
            queue: None,
            is_enabled: true,
            prefixes: Vec::new(),
        };
        routes.groups.insert(number, group);
        Ok(number)
    })
}

pub(crate) fn close_group(number: u64) -> Result<(), u32> {
    with(|routes| routes.close_group(number))
}

pub(crate) fn has_group(number: u64) -> bool {
    with(|routes| routes.groups.contains_key(&number))
}

pub(crate) fn bind_group(number: u64, queue: Option<u64>) -> Result<(), u32> {
    with(|routes| {
        routes.group(number)?.queue = queue;
        Ok(())
    })
}

pub(crate) fn is_enabled(number: u64) -> Result<bool, u32> {
    with(|routes| Ok(routes.group(number)?.is_enabled))
}

pub(crate) fn enable_group(number: u64, is_enabled: bool) -> Result<(), u32> {
    with(|routes| {
        routes.group(number)?.is_enabled = is_enabled;
        Ok(())
    })
}

pub(crate) fn add(group: u64, text: &str, context: u64) -> Result<(), u32> {
    let prefix = prefix_of(text)?;
    with(|routes| routes.add(group, prefix, context))
}

pub(crate) fn add_to_queue(queue: u64, text: &str) -> Result<(), u32> {
    let prefix = prefix_of(text)?;
    with(|routes| {
        routes.groups.entry(queue).or_insert_with(|| Group {
            session: 0,
            queue: Some(queue),
            is_enabled: true,
            prefixes: Vec::new(),
        });
        routes.add(queue, prefix, 0)
    })
}

pub(crate) fn remove(group: u64, text: Option<&str>) -> Result<(), u32> {
    let wanted = text.map(prefix_of).transpose()?;
    with(|routes| {
        let prefixes = &mut routes.group(group)?.prefixes;
        let is_wanted = |prefix: &Prefix| wanted.as_ref().is_none_or(|wanted| wanted == prefix);
        let gone: Vec<_> = prefixes
            .extract_if(.., |(prefix, _)| is_wanted(prefix))
            .collect();
        if gone.is_empty() && wanted.is_some() {
            return Err(code::FILE_NOT_FOUND);
        }
        for (prefix, _) in gone {
            routes.leave_port(&prefix);
        }
        Ok(())
    })
}
