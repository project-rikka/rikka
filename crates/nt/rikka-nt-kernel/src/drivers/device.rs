use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_machine::{Machine, Refusal};
use rikka_nt_ring0_abi::{Asking, Flat, Opening as Wish, OrderKind};
use rikka_nt_shared::{Condvar, Mutex, Private};

use super::{current, host};
use crate::devices::{Control, Device, Opening};
use crate::io::{Progress, Request};
use crate::objects::{Foreign, Name, Object};
use crate::process::Process;
use crate::session::Session;
use crate::text::to_utf16_bytes;
use crate::thread::current_thread_id;

const READ: u64 = 3;
const WRITE: u64 = 4;
const CONTROL: u64 = 14;
const LINK_LIMIT: usize = 32;
const ALIGNMENT: usize = 16;

#[derive(Debug, Default)]
struct Known {
    devices: BTreeMap<String, u64>,
    links: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
pub(crate) struct Names(Mutex<Known>);

fn normal(path: &str) -> String {
    const LOCAL: &str = "\\??\\";
    let folded = path.to_lowercase();
    let prefixes = [
        "\\??\\global\\",
        "\\dosdevices\\global\\",
        "\\global??\\",
        "\\dosdevices\\",
    ];
    let rest = prefixes
        .iter()
        .find_map(|prefix| folded.strip_prefix(prefix));
    rest.map_or_else(|| folded.clone(), |rest| format!("{LOCAL}{rest}"))
}

impl Names {
    pub(super) fn name(&self, path: &str, device: u64) -> Result<(), NtStatus> {
        if !path.starts_with('\\') {
            return Err(NtStatus::OBJECT_NAME_INVALID);
        }
        let namespace = &Session::current().namespace;
        if namespace.open(&Name::absolute(path)).is_ok() {
            return Err(NtStatus::OBJECT_NAME_COLLISION);
        }
        self.0.lock().devices.insert(normal(path), device);
        let object = Object::Foreign(Foreign {
            kind: "Device",
            data: Arc::new(device),
        });
        namespace.add_permanent(path, Arc::new(object));
        Ok(())
    }

    pub(super) fn forget(&self, device: u64) {
        let mut known = self.0.lock();
        let path = known.devices.iter().find(|(_, known)| **known == device);
        let path = path.map(|(path, _)| path.clone());
        if let Some(path) = path {
            known.devices.remove(&path);
            drop(known);
            remove(&path);
        }
    }

    pub(super) fn link(&self, path: &str, target: String) -> Result<(), NtStatus> {
        if !path.starts_with('\\') {
            return Err(NtStatus::OBJECT_NAME_INVALID);
        }
        let key = normal(path);
        let mut known = self.0.lock();
        if known.links.contains_key(&key) {
            return Err(NtStatus::OBJECT_NAME_COLLISION);
        }
        known.links.insert(key, target.clone());
        drop(known);
        Session::current().namespace.link(path, vec![target]);
        Ok(())
    }

    pub(super) fn unlink(&self, path: &str) -> Result<(), NtStatus> {
        let key = normal(path);
        let removed = self.0.lock().links.remove(&key);
        removed.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        Session::current().namespace.link(path, Vec::new());
        Ok(())
    }

    pub(super) fn find(&self, path: &str) -> Option<(u64, String)> {
        let known = self.0.lock();
        if known.devices.is_empty() {
            return None;
        }
        let mut path = path.to_owned();
        for _ in 0..LINK_LIMIT {
            let folded = normal(&path);
            let kept = path.len().checked_sub(folded.len());
            let ends = folded
                .match_indices('\\')
                .map(|(at, _)| at)
                .skip(1)
                .chain([folded.len()]);
            let ends: Vec<_> = ends.collect();
            let rest = |end: usize| -> String {
                let original = kept.and_then(|shift| path.get(shift + end..));
                original.unwrap_or(&folded[end..]).to_owned()
            };
            let mut next = None;
            for &end in ends.iter().rev() {
                if let Some(&device) = known.devices.get(&folded[..end]) {
                    return Some((device, rest(end)));
                }
                if let Some(target) = known.links.get(&folded[..end]) {
                    next = Some(format!("{target}{}", rest(end)));
                    break;
                }
            }
            path = next?;
        }
        None
    }
}

fn remove(path: &str) {
    let namespace = &Session::current().namespace;
    if let Ok(object) = namespace.open(&Name::absolute(path)) {
        namespace.remove(&object);
    }
}

pub(super) fn refused(Refusal(status): Refusal) -> NtStatus {
    NtStatus(status)
}

pub(super) fn bytes_of(words: &[u64]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

struct File {
    address: AtomicU64,
}

impl fmt::Debug for File {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "File({:#x})",
            self.address.load(Ordering::Relaxed)
        )
    }
}

fn list_of(attributes: &[(String, Vec<u8>)]) -> Vec<u8> {
    const STEP: usize = 4;
    let mut list = Vec::new();
    for (index, (name, value)) in attributes.iter().enumerate() {
        let start = list.len();
        list.extend([0; 5]);
        list.push(name.len() as u8);
        list.extend((value.len() as u16).to_le_bytes());
        list.extend(name.as_bytes());
        list.push(0);
        list.extend(value);
        if index + 1 < attributes.len() {
            list.resize(list.len().next_multiple_of(STEP), 0);
            let next = (list.len() - start) as u32;
            list[start..start + STEP].copy_from_slice(&next.to_le_bytes());
        }
    }
    list
}

pub(super) fn open(
    device: u64,
    rest: &str,
    opening: &Opening,
) -> Result<Arc<dyn Device>, NtStatus> {
    let host = current().host()?;
    let process = Process::current().id().into();
    let thread = current_thread_id().into();
    let (access, sharing) = (opening.access.into(), opening.sharing.into());
    let options = (opening.disposition << 24 | opening.options).into();
    let rest = to_utf16_bytes(rest);
    let attributes = list_of(&opening.attributes);
    let address = host.within(move |_| {
        host::with_machine(|machine| {
            let wish_len = size_of::<Wish>();
            let attributes_at = (wish_len + rest.len()).next_multiple_of(ALIGNMENT);
            let place = machine
                .take(attributes_at + attributes.len())
                .map_err(host::failed)?;
            let wish = Wish {
                device,
                name: [place + wish_len as u64, rest.len() as u64],
                access,
                sharing,
                options,
                is_synchronous: 1,
                process,
                thread,
                attributes: [place + attributes_at as u64, attributes.len() as u64],
            };
            let mut told = wish.as_bytes().to_vec();
            told.extend(&rest);
            told.resize(attributes_at, 0);
            told.extend(&attributes);
            let written = machine.write(place, &told);
            let opened = written.and_then(|()| machine.order(OrderKind::Open, [place, 0, 0]));
            machine.give_back(place);
            opened.map_err(host::failed)?.map_err(refused)
        })
    })?;
    Ok(Arc::new(File {
        address: AtomicU64::new(address),
    }))
}

struct Pending {
    request: Arc<Request>,
    place: u64,
    output: u64,
    room: usize,
    progress: Arc<Dispatch>,
}

#[derive(Default)]
struct Dispatch {
    has_returned: Mutex<bool>,
    changed: Condvar,
}

impl Dispatch {
    fn note_returned(&self) {
        *self.has_returned.lock() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let runs = |has_returned: &mut bool| !*has_returned;
        drop(self.changed.wait_while(self.has_returned.lock(), runs));
    }
}

struct Ask {
    file: u64,
    major: u64,
    code: u32,
    input: Vec<u8>,
    output: Vec<u8>,
    room: usize,
    raw_input: u64,
    input_len: usize,
    process: u64,
    thread: u64,
    returns_through_input: bool,
    returns_by_itself: bool,
}

fn send(
    machine: &Machine,
    ask: &Ask,
    request: &Arc<Request>,
    progress: &Arc<Dispatch>,
) -> Result<(), NtStatus> {
    let input_at = size_of::<Asking>().next_multiple_of(ALIGNMENT);
    let input_room = if ask.returns_through_input {
        ask.input.len().max(ask.room)
    } else {
        ask.input.len()
    };
    let output_at = (input_at + input_room).next_multiple_of(ALIGNMENT);
    let output_room = if ask.returns_through_input || ask.returns_by_itself {
        0
    } else {
        ask.room
    };
    let place = machine
        .take(output_at + output_room.max(ask.output.len()))
        .map_err(host::failed)?;
    let (input, output) = (place + input_at as u64, place + output_at as u64);
    let pending = {
        let _shared = Private::leave();
        Box::new(Pending {
            request: request.clone(),
            place,
            output: if ask.returns_through_input {
                input
            } else {
                output
            },
            room: if ask.major == WRITE || ask.returns_by_itself {
                0
            } else {
                ask.room
            },
            progress: progress.clone(),
        })
    };
    let cookie = Box::into_raw(pending) as u64;
    let asking = Asking {
        file: ask.file,
        major: ask.major,
        code: ask.code.into(),
        input,
        input_len: ask.input_len as u64,
        output,
        output_len: ask.room as u64,
        raw_input: ask.raw_input,
        raw_output: request.buffer(),
        offset: 0,
        cookie,
        process: ask.process,
        thread: ask.thread,
    };
    let sent = machine
        .write(input, &ask.input)
        .and_then(|()| machine.write(output, &ask.output))
        .and_then(|()| machine.write(place, asking.as_bytes()));
    let sent = sent.and_then(|()| {
        let file = ask.file;
        request.when_recalled(move || recall(file, cookie));
        let token = Arc::into_raw(progress.clone()) as u64;
        machine
            .post(OrderKind::Ask, [place, token, 0])
            .inspect_err(|_| answered(token))
    });
    sent.map_err(|error| {
        machine.give_back(place);
        let _shared = Private::leave();
        drop(unsafe { Box::from_raw(cookie as *mut Pending) });
        host::failed(error)
    })
}

fn recall(file: u64, cookie: u64) {
    let Ok(host) = current().host() else {
        return;
    };
    host.post(move |_| {
        let _ = host::with_machine(|machine| {
            let posted = machine.post(OrderKind::Cancel, [file, 0, cookie]);
            posted.map_err(host::failed)
        });
    });
}

pub(super) fn completed(machine: &Machine, cookie: u64, status: u32, information: u64) {
    const IS_ERROR: u32 = 3;
    let _shared = Private::leave();
    let pending = unsafe { Box::from_raw(cookie as *mut Pending) };
    let Pending {
        request,
        place,
        output,
        room,
        progress,
    } = *pending;
    let has_output = status >> 30 != IS_ERROR;
    let len = if has_output {
        room.min(information as usize)
    } else {
        0
    };
    let bytes = machine.read(output, len).unwrap_or_default();
    machine.give_back(place);
    request.complete_moved(NtStatus(status), &bytes, information as usize);
    progress.note_returned();
}

pub(super) fn answered(token: u64) {
    if token != 0 {
        let _shared = Private::leave();
        let progress = unsafe { Arc::from_raw(token as *const Dispatch) };
        progress.note_returned();
    }
}

impl File {
    fn ask(&self, ask: Ask, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let host = current().host()?;
        if !request.begin_try() {
            return Ok(Progress::Pending);
        }
        request.defer();
        let request = request.clone();
        let progress = Arc::<Dispatch>::default();
        let told = progress.clone();
        host.post(move |_| {
            let sent = host::with_machine(|machine| send(machine, &ask, &request, &told));
            if let Err(status) = sent {
                request.conclude(Err(status));
                told.note_returned();
            }
        });
        progress.wait();
        Ok(Progress::Pending)
    }

    fn asking(&self, major: u64) -> Ask {
        Ask {
            file: self.address.load(Ordering::Acquire),
            major,
            code: 0,
            input: Vec::new(),
            output: Vec::new(),
            room: 0,
            raw_input: 0,
            input_len: 0,
            process: Process::current().id().into(),
            thread: current_thread_id().into(),
            returns_through_input: false,
            returns_by_itself: false,
        }
    }
}

impl Device for File {
    fn driver_file(&self) -> Option<u64> {
        Some(self.address.load(Ordering::Acquire))
    }

    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        const METHOD: u32 = 3;
        const BUFFERED: u32 = 0;
        const RAW: u32 = 3;
        if call.code & METHOD != RAW && call.input.len() != call.input_len {
            return Err(NtStatus::ACCESS_VIOLATION);
        }
        let ask = Ask {
            code: call.code,
            input: call.input,
            room: call.capacity,
            raw_input: call.raw_input,
            input_len: call.input_len,
            returns_through_input: call.code & METHOD == BUFFERED,
            returns_by_itself: call.code & METHOD == RAW,
            ..self.asking(CONTROL)
        };
        self.ask(ask, request)
    }

    fn read(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let ask = Ask {
            room: request.capacity(),
            ..self.asking(READ)
        };
        self.ask(ask, request)
    }

    fn write(&self, bytes: Vec<u8>, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let ask = Ask {
            room: bytes.len(),
            output: bytes,
            ..self.asking(WRITE)
        };
        self.ask(ask, request)
    }

    fn close(&self) {
        let address = self.address.swap(0, Ordering::AcqRel);
        if address == 0 {
            return;
        }
        if let Ok(host) = current().host() {
            let closed = host.within(move |_| {
                host::with_machine(|machine| {
                    let closed = machine.order(OrderKind::Close, [address, 0, 0]);
                    closed.map_err(host::failed)?.map_err(refused)
                })
            });
            if let Err(status) = closed {
                tracing::warn!(%status, "failed to close file of a driver");
            }
        }
    }
}
