use std::collections::BTreeMap;

use crate::error::{Error, Result};

const STOP: u8 = 0;
const BOOL: u8 = 2;
const BYTE: u8 = 3;
const DOUBLE: u8 = 4;
const I16: u8 = 6;
const I32: u8 = 8;
const I64: u8 = 10;
const STRING: u8 = 11;
const STRUCT: u8 = 12;
const MAP: u8 = 13;
const SET: u8 = 14;
const LIST: u8 = 15;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Bool(bool),
    Byte(i8),
    Double(f64),
    I16(i16),
    I32(i32),
    I64(i64),
    Binary(Vec<u8>),
    Struct(Fields),
    Map(Vec<(Value, Value)>),
    Set(Vec<Value>),
    List(Vec<Value>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Fields(BTreeMap<i16, Value>);

impl Fields {
    #[must_use]
    pub(crate) fn new() -> Fields {
        Fields::default()
    }

    #[must_use]
    pub(crate) fn with(mut self, id: i16, value: impl Into<Option<Value>>) -> Fields {
        if let Some(value) = value.into() {
            self.0.insert(id, value);
        }
        self
    }

    pub(crate) fn set(&mut self, id: i16, value: Value) {
        self.0.insert(id, value);
    }

    #[must_use]
    pub(crate) fn get(&self, id: i16) -> Option<&Value> {
        self.0.get(&id)
    }

    #[must_use]
    pub(crate) fn string(&self, id: i16) -> Option<String> {
        match self.get(id)? {
            Value::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn binary(&self, id: i16) -> Option<&[u8]> {
        match self.get(id)? {
            Value::Binary(bytes) => Some(bytes),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn boolean(&self, id: i16) -> Option<bool> {
        match self.get(id)? {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn integer(&self, id: i16) -> Option<i64> {
        match self.get(id)? {
            Value::Byte(value) => Some(i64::from(*value)),
            Value::I16(value) => Some(i64::from(*value)),
            Value::I32(value) => Some(i64::from(*value)),
            Value::I64(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn structure(&self, id: i16) -> Option<&Fields> {
        match self.get(id)? {
            Value::Struct(fields) => Some(fields),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn list(&self, id: i16) -> &[Value] {
        match self.get(id) {
            Some(Value::List(items) | Value::Set(items)) => items,
            _ => &[],
        }
    }

    #[must_use]
    pub(crate) fn union(&self) -> Option<(i16, &Value)> {
        self.0.iter().next().map(|(id, value)| (*id, value))
    }
}

impl Value {
    #[must_use]
    pub(crate) fn string(text: impl Into<String>) -> Value {
        Value::Binary(text.into().into_bytes())
    }

    #[must_use]
    pub(crate) fn as_struct(&self) -> Option<&Fields> {
        match self {
            Value::Struct(fields) => Some(fields),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Value::Binary(bytes) => std::str::from_utf8(bytes).ok(),
            _ => None,
        }
    }

    fn kind(&self) -> u8 {
        match self {
            Value::Bool(_) => BOOL,
            Value::Byte(_) => BYTE,
            Value::Double(_) => DOUBLE,
            Value::I16(_) => I16,
            Value::I32(_) => I32,
            Value::I64(_) => I64,
            Value::Binary(_) => STRING,
            Value::Struct(_) => STRUCT,
            Value::Map(_) => MAP,
            Value::Set(_) => SET,
            Value::List(_) => LIST,
        }
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Fields> {
    let mut reader = Reader { bytes, at: 0 };
    reader.fields(0)
}

#[must_use]
pub(crate) fn encode(fields: &Fields) -> Vec<u8> {
    let mut out = Vec::new();
    write_fields(&mut out, fields);
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8]> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len());
        let end = end.ok_or(Error::Malformed("thrift data ends early"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> Result<i16> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn i32(&mut self) -> Result<i32> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes(
            bytes
                .try_into()
                .map_err(|_| Error::Malformed("short i32"))?,
        ))
    }

    fn i64(&mut self) -> Result<i64> {
        let bytes = self.take(8)?;
        Ok(i64::from_be_bytes(
            bytes
                .try_into()
                .map_err(|_| Error::Malformed("short i64"))?,
        ))
    }

    fn length(&mut self) -> Result<usize> {
        usize::try_from(self.i32()?).map_err(|_| Error::Malformed("negative thrift length"))
    }

    fn fields(&mut self, depth: usize) -> Result<Fields> {
        if depth > MAX_DEPTH {
            return Err(Error::Malformed("thrift data nests too deeply"));
        }
        let mut fields = Fields::new();
        loop {
            let kind = self.byte()?;
            if kind == STOP {
                return Ok(fields);
            }
            let id = self.i16()?;
            let value = self.value(kind, depth)?;
            fields.set(id, value);
        }
    }

    fn value(&mut self, kind: u8, depth: usize) -> Result<Value> {
        Ok(match kind {
            BOOL => Value::Bool(self.byte()? != 0),
            BYTE => Value::Byte(self.byte()? as i8),
            DOUBLE => Value::Double(f64::from_bits(self.i64()? as u64)),
            I16 => Value::I16(self.i16()?),
            I32 => Value::I32(self.i32()?),
            I64 => Value::I64(self.i64()?),
            STRING => {
                let length = self.length()?;
                Value::Binary(self.take(length)?.to_vec())
            }
            STRUCT => Value::Struct(self.fields(depth + 1)?),
            MAP => {
                let key = self.byte()?;
                let value = self.byte()?;
                let count = self.length()?;
                let mut pairs = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    pairs.push((self.value(key, depth + 1)?, self.value(value, depth + 1)?));
                }
                Value::Map(pairs)
            }
            SET | LIST => {
                let element = self.byte()?;
                let count = self.length()?;
                let mut items = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    items.push(self.value(element, depth + 1)?);
                }
                if kind == SET {
                    Value::Set(items)
                } else {
                    Value::List(items)
                }
            }
            _ => return Err(Error::Malformed("unknown thrift type")),
        })
    }
}

fn write_fields(out: &mut Vec<u8>, fields: &Fields) {
    for (id, value) in &fields.0 {
        out.push(value.kind());
        out.extend_from_slice(&id.to_be_bytes());
        write_value(out, value);
    }
    out.push(STOP);
}

fn write_length(out: &mut Vec<u8>, length: usize) {
    out.extend_from_slice(&(length as i32).to_be_bytes());
}

fn element_kind(items: &[Value]) -> u8 {
    items.first().map_or(STRUCT, Value::kind)
}

fn write_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Bool(value) => out.push(u8::from(*value)),
        Value::Byte(value) => out.push(*value as u8),
        Value::Double(value) => out.extend_from_slice(&value.to_bits().to_be_bytes()),
        Value::I16(value) => out.extend_from_slice(&value.to_be_bytes()),
        Value::I32(value) => out.extend_from_slice(&value.to_be_bytes()),
        Value::I64(value) => out.extend_from_slice(&value.to_be_bytes()),
        Value::Binary(bytes) => {
            write_length(out, bytes.len());
            out.extend_from_slice(bytes);
        }
        Value::Struct(fields) => write_fields(out, fields),
        Value::Map(pairs) => {
            out.push(pairs.first().map_or(STRING, |(key, _)| key.kind()));
            out.push(pairs.first().map_or(STRING, |(_, value)| value.kind()));
            write_length(out, pairs.len());
            for (key, value) in pairs {
                write_value(out, key);
                write_value(out, value);
            }
        }
        Value::Set(items) | Value::List(items) => {
            out.push(element_kind(items));
            write_length(out, items.len());
            for item in items {
                write_value(out, item);
            }
        }
    }
}
