use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;
use std::rc::Rc;

use rikka_test_property::{Source, StateMachine, check_machine};
use rikka_wayland_wire::{ClientId, Connection, Interface, Object, Peer, SERVER_ID_START};

const MAX_CLIENT_OBJECTS: u32 = 0x00F0_0000;

static PROBE: Interface = Interface {
    index: 0,
    name: "probe",
    version: 1,
    requests: &[],
    events: &[],
};

#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u64,
    alive: bool,
    retired: bool,
}

#[derive(Debug)]
enum Operation {
    Insert(u32),
    Allocate,
    Retire(usize),
    Free(usize),
    Expire(usize),
    Lookup(u32),
}

struct Table {
    peer: Rc<Peer>,
    _remote: UnixStream,
    client: Vec<Option<Slot>>,
    server: BTreeMap<u32, Slot>,
    handles: Vec<Object>,
    newest: u64,
}

impl Table {
    fn new() -> Table {
        let (ours, theirs) = UnixStream::pair().unwrap();
        Table {
            peer: Peer::new(ClientId::new(1), Connection::new(ours)),
            _remote: theirs,
            client: vec![None],
            server: BTreeMap::new(),
            handles: Vec::new(),
            newest: 0,
        }
    }

    fn slot(&mut self, id: u32) -> Option<&mut Slot> {
        match id >= SERVER_ID_START {
            true => self.server.get_mut(&id),
            false => self.client.get_mut(id as usize)?.as_mut(),
        }
    }

    fn matching(&mut self, object: &Object) -> Option<&mut Slot> {
        self.slot(object.id())
            .filter(|slot| slot.generation == object.generation())
    }

    fn created(&mut self, object: Object) -> Slot {
        assert!(
            object.generation() > self.newest,
            "generation {} was handed out again",
            object.generation()
        );
        self.newest = object.generation();
        self.handles.push(object.clone());
        Slot {
            generation: object.generation(),
            alive: true,
            retired: false,
        }
    }

    fn handle(&self, source: &mut Source) -> usize {
        source.below(self.handles.len())
    }
}

impl StateMachine for Table {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let next = self.client.len() as u32;
        let known = self.server.keys().copied().collect::<Vec<_>>();
        match source.below(8) {
            _ if self.handles.is_empty() && source.bool() => Operation::Allocate,
            0 | 1 => {
                let reused = source.int(0..next);
                Operation::Insert(source.pick(&[
                    0,
                    next,
                    next,
                    next + 1,
                    reused,
                    MAX_CLIENT_OBJECTS + 1,
                ]))
            }
            2 => Operation::Allocate,
            3 if !self.handles.is_empty() => Operation::Retire(self.handle(source)),
            4 if !self.handles.is_empty() => Operation::Free(self.handle(source)),
            5 if !self.handles.is_empty() => Operation::Expire(self.handle(source)),
            6 if !known.is_empty() => Operation::Lookup(source.pick(&known)),
            _ => Operation::Lookup(source.int(0..=next)),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        match *operation {
            Operation::Insert(id) => {
                let index = id as usize;
                let free = id != 0
                    && id <= MAX_CLIENT_OBJECTS
                    && (index == self.client.len()
                        || self.client.get(index).is_some_and(Option::is_none));
                match self.peer.insert(id, &PROBE, 1) {
                    Ok(object) => {
                        assert!(free, "id {id} was accepted while taken or invalid");
                        let slot = self.created(object);
                        if index == self.client.len() {
                            self.client.push(None);
                        }
                        self.client[index] = Some(slot);
                    }
                    Err(_) => assert!(!free, "free id {id} was refused"),
                }
            }
            Operation::Allocate => {
                let object = self.peer.allocate(&PROBE, 1).expect("server ids remain");
                let id = object.id();
                assert!(id >= SERVER_ID_START);
                assert!(
                    !self.server.contains_key(&id),
                    "server id {id:#x} was handed out while still in use"
                );
                let slot = self.created(object);
                self.server.insert(id, slot);
            }
            Operation::Retire(handle) => {
                let object = self.handles[handle].clone();
                let expected = match self.matching(&object) {
                    Some(slot) if !slot.retired => {
                        slot.alive = false;
                        slot.retired = true;
                        true
                    }
                    _ => false,
                };
                assert_eq!(self.peer.retire(&object), expected);
            }
            Operation::Free(handle) => {
                let object = self.handles[handle].clone();
                if self.matching(&object).is_some() {
                    match object.id() >= SERVER_ID_START {
                        true => drop(self.server.remove(&object.id())),
                        false => self.client[object.id() as usize] = None,
                    }
                }
                self.peer.free(&object);
            }
            Operation::Expire(handle) => {
                let object = self.handles[handle].clone();
                if let Some(slot) = self.matching(&object) {
                    slot.alive = false;
                }
                object.expire();
            }
            Operation::Lookup(id) => {
                let live = self.slot(id).copied().filter(|slot| slot.alive);
                let found = self.peer.object(id);
                assert_eq!(
                    found.as_ref().map(Object::generation),
                    live.map(|slot| slot.generation)
                );
            }
        }
        let handles = self.handles.clone();
        for object in &handles {
            let alive = self.matching(object).is_some_and(|slot| slot.alive);
            assert_eq!(object.alive(), alive, "object {}", object.id());
        }
    }
}

#[test]
fn live_ids_are_never_handed_out_again_and_stale_handles_stay_dead() {
    check_machine(Table::new);
}
