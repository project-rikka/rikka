use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Mutex;

use super::configuration::installer_classes;
use super::ndr::{Reader, STREAM_START, Writer};
use crate::devices::{Control, Device};
use crate::hardware::{
    Change, Object, ObjectKind, Observer, Properties, PropertyKey, Tree, Value, kind,
};
use crate::io::{Progress, Request};
use crate::session::Session;

mod call {
    pub(super) const CREATE: u32 = 0x0047_0000;
    pub(super) const RESULTS: u32 = 0x0047_0007;
    pub(super) const WAIT: u32 = 0x0047_0008;
    pub(super) const SET_PROPERTY: u32 = 0x0047_000c;
}

mod flag {
    pub(super) const TELLS_OF_CHANGES: u32 = 1;
    pub(super) const HAS_ALL_PROPERTIES: u32 = 2;
}

#[derive(Debug)]
enum Scope {
    All,
    Named(Vec<String>),
}

#[derive(Clone, Debug)]
struct Condition {
    operator: u32,
    key: PropertyKey,
    kind: u32,
    value: Vec<u8>,
}

#[derive(Debug)]
struct Question {
    kind: ObjectKind,
    scope: Scope,
    flags: u32,
    wanted: Vec<PropertyKey>,
    conditions: Vec<Condition>,
}

#[derive(Debug)]
enum Action {
    Settled,
    Add(ObjectKind, String, Vec<(PropertyKey, Option<Value>)>),
    Remove(ObjectKind, String),
}

#[derive(Debug, Default)]
struct State {
    question: Option<Question>,
    actions: VecDeque<Action>,
    told: Vec<String>,
    waiting: Option<Arc<Request>>,
}

#[derive(Debug)]
pub(super) struct Query {
    me: Weak<Self>,
    state: Mutex<State>,
}

pub(super) fn property(reader: &mut Reader<'_>) -> Result<(PropertyKey, bool), NtStatus> {
    let set = reader.id()?;
    let number = reader.word()?;
    let _store = reader.word()?;
    let has_language = reader.has_target()?;
    Ok((PropertyKey { set, number }, has_language))
}

impl Question {
    fn read(bytes: &[u8]) -> Result<Self, NtStatus> {
        const ALL: u32 = 0;
        const ONE: u32 = 1;
        const SEVERAL: u32 = 2;
        const UNIT_LEN: usize = 2;
        let mut reader = Reader::new(bytes)?;
        if !reader.has_target()? {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let _activity = reader.id()?;
        let kind = match reader.word()? {
            1 => ObjectKind::Interface,
            2 => ObjectKind::Container,
            3 => ObjectKind::Device,
            4 => ObjectKind::InterfaceClass,
            7 => ObjectKind::InstallerClass,
            _ => return Err(NtStatus::NOT_SUPPORTED),
        };
        let _scope = reader.word()?;
        let scope_kind = reader.word()?;
        let has_scope = match scope_kind {
            ALL | ONE => reader.has_target()?,
            SEVERAL => {
                let _len = reader.word()?;
                reader.has_target()?
            }
            _ => return Err(NtStatus::INVALID_PARAMETER),
        };
        let flags = reader.word()?;
        let _languages_len = reader.word()?;
        let has_languages = reader.has_target()?;
        let _wanted_count = reader.word()?;
        let has_wanted = reader.has_target()?;
        let _condition_count = reader.word()?;
        let has_conditions = reader.has_target()?;
        let _parameter_count = reader.word()?;
        let _has_parameters = reader.has_target()?;

        let scope = match scope_kind {
            ONE if has_scope => Scope::Named(vec![reader.text()?]),
            SEVERAL if has_scope => {
                let ids = crate::text::from_utf16_bytes(reader.array(UNIT_LEN)?)?;
                let ids = ids.split('\0').filter(|id| !id.is_empty());
                Scope::Named(ids.map(str::to_owned).collect())
            }
            _ => Scope::All,
        };
        if has_languages {
            reader.array(UNIT_LEN)?;
        }
        let mut wanted = Vec::new();
        if has_wanted {
            let count = reader.word()?;
            let mut languages = 0;
            for _ in 0..count {
                let (key, has_language) = property(&mut reader)?;
                languages += u32::from(has_language);
                wanted.push(key);
            }
            for _ in 0..languages {
                reader.text()?;
            }
        }
        let mut conditions = Vec::new();
        if has_conditions {
            let count = reader.word()?;
            let mut targets = Vec::new();
            for _ in 0..count {
                let operator = reader.word()?;
                let (key, has_language) = property(&mut reader)?;
                let kind = reader.word()?;
                let _len = reader.word()?;
                targets.push((has_language, reader.has_target()?));
                conditions.push(Condition {
                    operator,
                    key,
                    kind,
                    value: Vec::new(),
                });
            }
            for (condition, (has_language, has_value)) in conditions.iter_mut().zip(targets) {
                if has_language {
                    reader.text()?;
                }
                if has_value {
                    condition.value = reader.array(1)?.to_vec();
                }
            }
        }
        Ok(Self {
            kind,
            scope,
            flags,
            wanted,
            conditions,
        })
    }

    fn accepts(&self, object: &Object) -> bool {
        let is_in_scope = match &self.scope {
            Scope::All => true,
            Scope::Named(ids) => ids.iter().any(|id| id.eq_ignore_ascii_case(&object.id)),
        };
        is_in_scope && all(&mut self.conditions.iter(), None, &object.properties)
    }

    fn addition(&self, object: Object) -> Action {
        let properties = if self.flags & flag::HAS_ALL_PROPERTIES != 0 {
            let all = object.properties.iter();
            all.map(|(key, value)| (*key, Some(value.clone())))
                .collect()
        } else {
            let wanted = self.wanted.iter();
            wanted
                .map(|key| (*key, object.properties.get(*key).cloned()))
                .collect()
        };
        Action::Add(self.kind, object.id, properties)
    }

    fn tells_of_changes(&self) -> bool {
        self.flags & flag::TELLS_OF_CHANGES != 0
    }
}

mod operator {
    pub(super) const COMPARISON: u32 = 0xfff;
    pub(super) const EXISTS: u32 = 1;
    pub(super) const EQUALS: u32 = 2;
    pub(super) const GREATER: u32 = 3;
    pub(super) const LESS: u32 = 4;
    pub(super) const GREATER_OR_EQUAL: u32 = 5;
    pub(super) const LESS_OR_EQUAL: u32 = 6;
    pub(super) const BEGINS_WITH: u32 = 7;
    pub(super) const ENDS_WITH: u32 = 8;
    pub(super) const CONTAINS: u32 = 9;
    pub(super) const COMMON_BITS: u32 = 10;
    pub(super) const ANY_BITS: u32 = 11;
    pub(super) const NOT: u32 = 0x1_0000;
    pub(super) const IGNORES_CASE: u32 = 0x2_0000;
    pub(super) const LIST: u32 = 0xf000;
    pub(super) const LIST_CONTAINS: u32 = 0x1000;
    pub(super) const LIST_BEGINS_WITH: u32 = 0x2000;
    pub(super) const LIST_ENDS_WITH: u32 = 0x3000;
    pub(super) const LIST_ELEMENT_CONTAINS: u32 = 0x4000;
    pub(super) const ARRAY_CONTAINS: u32 = 0x1000_0000;
    pub(super) const LOGIC: u32 = 0x0ff0_0000;
    pub(super) const AND_OPEN: u32 = 0x0010_0000;
    pub(super) const AND_CLOSE: u32 = 0x0020_0000;
    pub(super) const OR_OPEN: u32 = 0x0030_0000;
    pub(super) const OR_CLOSE: u32 = 0x0040_0000;
    pub(super) const NOT_OPEN: u32 = 0x0050_0000;
    pub(super) const NOT_CLOSE: u32 = 0x0060_0000;
}

type Conditions<'a> = std::slice::Iter<'a, Condition>;

fn all(conditions: &mut Conditions<'_>, end: Option<u32>, of: &Properties) -> bool {
    let mut holds = true;
    while let Some(held) = next(conditions, end, of) {
        holds &= held;
    }
    holds
}

fn next(conditions: &mut Conditions<'_>, end: Option<u32>, of: &Properties) -> Option<bool> {
    let condition = conditions.next()?;
    let logic = condition.operator & operator::LOGIC;
    if Some(logic) == end {
        return None;
    }
    Some(match logic {
        operator::AND_OPEN => all(conditions, Some(operator::AND_CLOSE), of),
        operator::NOT_OPEN => !all(conditions, Some(operator::NOT_CLOSE), of),
        operator::OR_OPEN => {
            let mut holds = false;
            while let Some(held) = next(conditions, Some(operator::OR_CLOSE), of) {
                holds |= held;
            }
            holds
        }
        _ => condition.holds(of.get(condition.key)),
    })
}

fn units(bytes: &[u8]) -> String {
    let text = crate::text::from_utf16_bytes(bytes).unwrap_or_default();
    text.trim_end_matches('\0').to_owned()
}

impl Condition {
    fn holds(&self, value: Option<&Value>) -> bool {
        let holds = match value {
            None => false,
            Some(_) if self.operator & operator::COMPARISON == operator::EXISTS => true,
            Some(value) => self.is_met(value),
        };
        holds != (self.operator & operator::NOT != 0)
    }

    fn is_met(&self, value: &Value) -> bool {
        const ID_LEN: usize = 16;
        if self.operator & operator::ARRAY_CONTAINS != 0 {
            return value
                .bytes()
                .chunks(self.value.len().clamp(1, ID_LEN))
                .any(|element| element == self.value);
        }
        let list = self.operator & operator::LIST;
        match value {
            Value::Texts(texts) if list != 0 => {
                let how = match list {
                    operator::LIST_CONTAINS => operator::EQUALS,
                    operator::LIST_BEGINS_WITH => operator::BEGINS_WITH,
                    operator::LIST_ENDS_WITH => operator::ENDS_WITH,
                    operator::LIST_ELEMENT_CONTAINS => operator::CONTAINS,
                    _ => return false,
                };
                texts.iter().any(|text| self.compares_text(how, text))
            }
            Value::Text(text) => self.compares_text(self.operator & operator::COMPARISON, text),
            value if value.kind() == self.kind => self.compares_number(&value.bytes()),
            _ => false,
        }
    }

    fn compares_text(&self, how: u32, text: &str) -> bool {
        let wanted = units(&self.value);
        let (text, wanted) = if self.operator & operator::IGNORES_CASE != 0 {
            (text.to_lowercase(), wanted.to_lowercase())
        } else {
            (text.to_owned(), wanted)
        };
        match how {
            operator::EQUALS => text == wanted,
            operator::BEGINS_WITH => text.starts_with(&wanted),
            operator::ENDS_WITH => text.ends_with(&wanted),
            operator::CONTAINS => text.contains(&wanted),
            operator::GREATER => text > wanted,
            operator::LESS => text < wanted,
            operator::GREATER_OR_EQUAL => text >= wanted,
            operator::LESS_OR_EQUAL => text <= wanted,
            _ => false,
        }
    }

    fn compares_number(&self, bytes: &[u8]) -> bool {
        let number = |bytes: &[u8]| {
            let mut whole = [0; 8];
            for (to, from) in whole.iter_mut().zip(bytes) {
                *to = *from;
            }
            u64::from_le_bytes(whole)
        };
        let (own, wanted) = (number(bytes), number(&self.value));
        match self.operator & operator::COMPARISON {
            operator::EQUALS => bytes == self.value,
            operator::GREATER => own > wanted,
            operator::LESS => own < wanted,
            operator::GREATER_OR_EQUAL => own >= wanted,
            operator::LESS_OR_EQUAL => own <= wanted,
            operator::COMMON_BITS => own & wanted != 0,
            operator::ANY_BITS => own | wanted != 0,
            _ => false,
        }
    }
}

impl Action {
    fn part(&self) -> Vec<u8> {
        const CHANGE: u32 = 0;
        const ADD: u32 = 1;
        const REMOVE: u32 = 3;
        const HAS_ALL_NOW: u32 = 1;
        let mut writer = Writer::default();
        writer.pointer(true);
        let (action, kind, id, properties) = match self {
            Self::Settled => {
                writer.word(CHANGE);
                writer.word(CHANGE);
                writer.word(HAS_ALL_NOW);
                return writer.into_part();
            }
            Self::Add(kind, id, properties) => (ADD, *kind, id, properties.as_slice()),
            Self::Remove(kind, id) => (REMOVE, *kind, id, [].as_slice()),
        };
        writer.word(action);
        writer.word(action);
        writer.word(kind as u32);
        writer.pointer(true);
        writer.word(properties.len() as u32);
        writer.pointer(!properties.is_empty());
        writer.text(id);
        if !properties.is_empty() {
            write_properties(&mut writer, properties);
        }
        writer.into_part()
    }
}

fn write_properties(writer: &mut Writer, properties: &[(PropertyKey, Option<Value>)]) {
    const STORE_OF_SYSTEM: u32 = 0;
    writer.word(properties.len() as u32);
    let contents: Vec<Vec<u8>> = properties
        .iter()
        .map(|(_, value)| value.as_ref().map(Value::bytes).unwrap_or_default())
        .collect();
    for ((key, value), contents) in properties.iter().zip(&contents) {
        writer.bytes(&key.bytes());
        writer.word(STORE_OF_SYSTEM);
        writer.pointer(false);
        writer.word(value.as_ref().map_or(kind::EMPTY, Value::kind));
        writer.word(contents.len() as u32);
        writer.pointer(!contents.is_empty());
    }
    for contents in contents.iter().filter(|contents| !contents.is_empty()) {
        writer.word(contents.len() as u32);
        writer.bytes(contents);
    }
}

fn header(call: u32, room: usize) -> Vec<u8> {
    [call, room as u32, 0, 0]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect()
}

const HEADER_LEN: usize = 16;

impl State {
    fn answer(&mut self, capacity: usize) -> Vec<u8> {
        const USUAL_ROOM: usize = 0x1000;
        let mut parts = STREAM_START.to_vec();
        let mut next_room = USUAL_ROOM;
        if capacity > HEADER_LEN {
            while let Some(action) = self.actions.front() {
                let part = action.part();
                if HEADER_LEN + parts.len() + part.len() > capacity {
                    next_room = USUAL_ROOM.max(HEADER_LEN + STREAM_START.len() + part.len());
                    break;
                }
                parts.extend(part);
                self.actions.pop_front();
            }
        }
        let goes_on = self
            .question
            .as_ref()
            .is_some_and(Question::tells_of_changes);
        let mut answer = match (self.actions.is_empty(), goes_on) {
            (false, _) => header(call::RESULTS, next_room),
            (true, true) => header(call::WAIT, HEADER_LEN),
            (true, false) => header(0, 0),
        };
        if parts.len() > STREAM_START.len() {
            answer.extend(parts);
        }
        answer
    }
}

impl Query {
    pub(super) fn open() -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            state: Mutex::default(),
        })
    }

    fn create(&self, input: &[u8]) -> Result<(), NtStatus> {
        let question = Question::read(input)?;
        let hardware = &Session::current().hardware;
        let me = self.me.clone();
        let tree = if question.tells_of_changes() {
            hardware.observe(me)
        } else {
            hardware.tree()
        };
        let objects = match question.kind {
            ObjectKind::InstallerClass => installer_classes()?,
            kind => tree.objects(kind),
        };
        let mut state = self.state.lock();
        for object in objects {
            if question.accepts(&object) {
                state.told.push(object.id.clone());
                state.actions.push_back(question.addition(object));
            }
        }
        state.actions.push_back(Action::Settled);
        state.question = Some(question);
        Ok(())
    }

    fn wait(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let mut state = self.state.lock();
        if state.actions.is_empty() {
            request.defer();
            state.waiting = Some(request.clone());
            return Ok(Progress::Pending);
        }
        Ok(Progress::done(state.answer(HEADER_LEN)))
    }
}

impl Observer for Query {
    fn changed(&self, tree: &Tree, change: &Change<'_>) {
        let (waiting, answer) = {
            let mut state = self.state.lock();
            let Some(question) = state.question.take() else {
                return;
            };
            if change.is_arrival() {
                for object in tree.objects(question.kind) {
                    let is_new = !state.told.contains(&object.id);
                    if is_new && question.accepts(&object) {
                        state.told.push(object.id.clone());
                        state.actions.push_back(question.addition(object));
                    }
                }
            } else {
                let left = tree.objects(question.kind);
                let is_there = |id: &String| left.iter().any(|object| object.id == *id);
                let gone: Vec<_> = state.told.extract_if(.., |id| !is_there(id)).collect();
                let gone = gone.into_iter();
                state
                    .actions
                    .extend(gone.map(|id| Action::Remove(question.kind, id)));
            }
            state.question = Some(question);
            if state.actions.is_empty() {
                return;
            }
            let Some(waiting) = state.waiting.take() else {
                return;
            };
            (waiting, state.answer(HEADER_LEN))
        };
        waiting.finish(Ok(Progress::done(answer)));
    }
}

impl Device for Query {
    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        if call.code != call::SET_PROPERTY && call.capacity < HEADER_LEN {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        match call.code {
            call::CREATE => {
                self.create(&call.input)?;
                Ok(Progress::done(self.state.lock().answer(call.capacity)))
            }
            call::RESULTS => Ok(Progress::done(self.state.lock().answer(call.capacity))),
            call::WAIT => self.wait(request),
            call::SET_PROPERTY => Ok(Progress::done(Vec::new())),
            _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
        }
    }

    fn close(&self) {
        let waiting = self.state.lock().waiting.take();
        if let Some(waiting) = waiting {
            waiting.finish(Err(NtStatus::CANCELLED));
        }
    }
}
