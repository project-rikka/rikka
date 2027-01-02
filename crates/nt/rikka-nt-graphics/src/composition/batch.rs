use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{ObjectRef, User};

use super::resources::kind::{self, ResourceKind};
use super::resources::{Node, Resource, visual};

#[derive(Clone, Debug)]
pub(super) enum Value {
    Integer(i64),
    Number(f32),
    Bytes(Vec<u8>),
    Reference(u32),
    References(Vec<u32>),
    Object(Option<ObjectRef>),
    Animation(u32),
}

#[derive(Clone, Debug)]
pub(super) enum Command {
    Create {
        resource: u32,
        node: Node,
    },
    Open {
        resource: u32,
        kind: ResourceKind,
        object: ObjectRef,
    },
    Release {
        resource: u32,
    },
    Set {
        resource: u32,
        property: u32,
        value: Value,
    },
    AddChild {
        parent: u32,
        child: u32,
        is_above: bool,
        neighbor: u32,
    },
    RemoveChild {
        parent: u32,
        child: u32,
    },
    Tag {
        resource: u32,
        tag: u64,
    },
    Share {
        resource: u32,
        answer: User<Handle>,
    },
    Watch {
        resource: u32,
        callback: u32,
    },
    Nothing,
}

mod code {
    pub(super) const MORE: u32 = 0;
    pub(super) const START_CHANNEL: u32 = 1;
    pub(super) const CREATE: u32 = 2;
    pub(super) const OPEN: u32 = 3;
    pub(super) const RELEASE: u32 = 4;
    pub(super) const SET_CHANNEL: u32 = 5;
    pub(super) const ASK_TIME: u32 = 6;
    pub(super) const CAPTURE_POINTER: u32 = 7;
    pub(super) const START: u32 = 8;
    pub(super) const SHARE: u32 = 9;
    pub(super) const SET_CALLBACK: u32 = 10;
    pub(super) const SET_INTEGER: u32 = 11;
    pub(super) const SET_NUMBER: u32 = 12;
    pub(super) const SET_OBJECT: u32 = 13;
    pub(super) const SET_OBJECTS: u32 = 14;
    pub(super) const SET_BYTES: u32 = 15;
    pub(super) const SET_REFERENCE: u32 = 16;
    pub(super) const SET_REFERENCES: u32 = 17;
    pub(super) const SET_ANIMATION: u32 = 18;
    pub(super) const TAG: u32 = 19;
    pub(super) const ADD_CHILD: u32 = 20;
    pub(super) const CAPTURE_PICTURE: u32 = 21;
    pub(super) const SET_INPUT: u32 = 22;
    pub(super) const REMOVE_CHILD: u32 = 23;
}

const MALFORMED: NtStatus = NtStatus::INVALID_PARAMETER;

struct Reader<'a> {
    rest: &'a [u8],
    place: User<u8>,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], NtStatus> {
        let (taken, rest) = self.rest.split_at_checked(len).ok_or(MALFORMED)?;
        self.rest = rest;
        self.place = self.place.byte_offset(len);
        Ok(taken)
    }

    fn half(&mut self) -> Result<u32, NtStatus> {
        let bytes = self.take(size_of::<u32>())?;
        Ok(bytes
            .iter()
            .rev()
            .fold(0, |value, byte| value << 8 | u32::from(*byte)))
    }

    fn word(&mut self) -> Result<u64, NtStatus> {
        let (low, high) = (self.half()?, self.half()?);
        Ok(u64::from(high) << 32 | u64::from(low))
    }
}

fn object(handle: u64) -> Option<ObjectRef> {
    ObjectRef::from_handle(Handle(handle)).ok()
}

pub(super) fn read(place: User<u8>, len: usize) -> Result<Vec<Command>, NtStatus> {
    let bytes = place.read_all(len)?;
    let mut commands = Vec::new();
    let mut reader = Reader {
        rest: &bytes,
        place,
    };
    while !reader.rest.is_empty() {
        let code = reader.half()?;
        if code == code::MORE {
            reader.half()?;
            let (address, len) = (reader.word()?, reader.word()?);
            commands.extend(read(User::new(address), len as u32 as usize)?);
            continue;
        }
        let resource = reader.half()?;
        let command = read_one(code, resource, &mut reader).inspect_err(
            |status| tracing::warn!(%status, code, resource, "command for visuals is not understood"),
        )?;
        commands.push(command);
    }
    Ok(commands)
}

fn read_one(code: u32, resource: u32, reader: &mut Reader<'_>) -> Result<Command, NtStatus> {
    let set = |property: u32, value: Value| Command::Set {
        resource,
        property,
        value,
    };
    Ok(match code {
        code::CREATE => {
            let kind = kind::numbered(reader.half()?);
            reader.half()?;
            Command::Create {
                resource,
                node: Resource::node(kind),
            }
        }
        code::OPEN => {
            let handle = reader.word()?;
            let kind = kind::numbered(reader.half()?);
            reader.half()?;
            Command::Open {
                resource,
                kind,
                object: ObjectRef::from_handle(Handle(handle))?,
            }
        }
        code::RELEASE => Command::Release { resource },
        code::SET_INTEGER => {
            let property = reader.half()?;
            reader.half()?;
            set(property, Value::Integer(reader.word()? as i64))
        }
        code::SET_NUMBER => {
            let property = reader.half()?;
            set(property, Value::Number(f32::from_bits(reader.half()?)))
        }
        code::SET_OBJECT => {
            let property = reader.half()?;
            reader.half()?;
            set(property, Value::Object(object(reader.word()?)))
        }
        code::SET_OBJECTS => {
            reader.half()?;
            let count = reader.half()?;
            for _ in 0..count {
                reader.word()?;
            }
            Command::Nothing
        }
        code::SET_BYTES => {
            let property = reader.half()?;
            let len = reader.half()? as usize;
            let bytes = reader.take(len.next_multiple_of(size_of::<u32>()))?;
            set(property, Value::Bytes(bytes[..len].to_vec()))
        }
        code::SET_REFERENCE => {
            let property = reader.half()?;
            set(property, Value::Reference(reader.half()?))
        }
        code::SET_REFERENCES => {
            let property = reader.half()?;
            let count = reader.half()?;
            let all = (0..count)
                .map(|_| reader.half())
                .collect::<Result<_, _>>()?;
            set(property, Value::References(all))
        }
        code::SET_ANIMATION => {
            let property = reader.half()?;
            set(property, Value::Animation(reader.half()?))
        }
        code::TAG => Command::Tag {
            resource,
            tag: reader.word()?,
        },
        code::ADD_CHILD => Command::AddChild {
            parent: resource,
            child: reader.half()?,
            is_above: reader.half()? != 0,
            neighbor: reader.half()?,
        },
        code::REMOVE_CHILD => Command::RemoveChild {
            parent: resource,
            child: reader.half()?,
        },
        code::SET_CALLBACK => Command::Watch {
            resource,
            callback: reader.half()?,
        },
        code::START => {
            reader.half()?;
            Command::Nothing
        }
        code::START_CHANNEL => Command::Nothing,
        code::SET_INPUT => set(visual::INPUT, Value::Object(object(reader.word()?))),
        code::SET_CHANNEL => {
            reader.word()?;
            Command::Nothing
        }
        code::CAPTURE_POINTER => {
            reader.take(0x10)?;
            Command::Nothing
        }
        code::SHARE => {
            let answer = reader.place.cast();
            reader.word()?;
            Command::Share { resource, answer }
        }
        code::ASK_TIME => {
            let asked = reader.word()?;
            reader.place.cast::<u64>().write(asked)?;
            reader.word()?;
            Command::Nothing
        }
        code::CAPTURE_PICTURE => {
            const REST_LEN: usize = 0x40;
            reader.take(REST_LEN)?;
            Command::Nothing
        }
        _ => return Err(MALFORMED),
    })
}
