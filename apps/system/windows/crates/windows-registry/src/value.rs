#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ValueType(pub u32);

impl ValueType {
    pub const NONE: ValueType = ValueType(0);
    pub const SZ: ValueType = ValueType(1);
    pub const EXPAND_SZ: ValueType = ValueType(2);
    pub const BINARY: ValueType = ValueType(3);
    pub const DWORD: ValueType = ValueType(4);
    pub const DWORD_BIG_ENDIAN: ValueType = ValueType(5);
    pub const LINK: ValueType = ValueType(6);
    pub const MULTI_SZ: ValueType = ValueType(7);
    pub const RESOURCE_LIST: ValueType = ValueType(8);
    pub const FULL_RESOURCE_DESCRIPTOR: ValueType = ValueType(9);
    pub const RESOURCE_REQUIREMENTS_LIST: ValueType = ValueType(10);
    pub const QWORD: ValueType = ValueType(11);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    String(String),
    ExpandString(String),
    MultiString(Vec<String>),
    Dword(u32),
    Qword(u64),
    Binary(Vec<u8>),
    Other { kind: ValueType, data: Vec<u8> },
}

impl Value {
    #[must_use]
    pub fn from_data(kind: ValueType, data: Vec<u8>) -> Value {
        let typed = match kind {
            ValueType::SZ => terminated_string(&data).map(Value::String),
            ValueType::EXPAND_SZ => terminated_string(&data).map(Value::ExpandString),
            ValueType::MULTI_SZ => multi_string(&data).map(Value::MultiString),
            ValueType::DWORD => <[u8; 4]>::try_from(data.as_slice())
                .ok()
                .map(|bytes| Value::Dword(u32::from_le_bytes(bytes))),
            ValueType::QWORD => <[u8; 8]>::try_from(data.as_slice())
                .ok()
                .map(|bytes| Value::Qword(u64::from_le_bytes(bytes))),
            ValueType::BINARY => return Value::Binary(data),
            _ => None,
        };
        match typed {
            Some(value) if value.to_data() == data => value,
            _ => Value::Other { kind, data },
        }
    }

    #[must_use]
    pub fn kind(&self) -> ValueType {
        match self {
            Value::String(_) => ValueType::SZ,
            Value::ExpandString(_) => ValueType::EXPAND_SZ,
            Value::MultiString(_) => ValueType::MULTI_SZ,
            Value::Dword(_) => ValueType::DWORD,
            Value::Qword(_) => ValueType::QWORD,
            Value::Binary(_) => ValueType::BINARY,
            Value::Other { kind, .. } => *kind,
        }
    }

    #[must_use]
    pub fn to_data(&self) -> Vec<u8> {
        match self {
            Value::String(text) | Value::ExpandString(text) => {
                to_bytes(text.encode_utf16().chain([0]))
            }
            Value::MultiString(texts) => to_bytes(
                texts
                    .iter()
                    .flat_map(|text| text.encode_utf16().chain([0]))
                    .chain([0]),
            ),
            Value::Dword(number) => number.to_le_bytes().to_vec(),
            Value::Qword(number) => number.to_le_bytes().to_vec(),
            Value::Binary(data) | Value::Other { data, .. } => data.clone(),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) | Value::ExpandString(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_dword(&self) -> Option<u32> {
        match self {
            Value::Dword(number) => Some(*number),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::String(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::String(text)
    }
}

impl From<u32> for Value {
    fn from(number: u32) -> Value {
        Value::Dword(number)
    }
}

impl From<u64> for Value {
    fn from(number: u64) -> Value {
        Value::Qword(number)
    }
}

pub(crate) fn to_units(data: &[u8]) -> Option<Vec<u16>> {
    let (pairs, rest) = data.as_chunks::<2>();
    rest.is_empty()
        .then(|| pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect())
}

pub(crate) fn to_bytes(units: impl IntoIterator<Item = u16>) -> Vec<u8> {
    units.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn terminated_string(data: &[u8]) -> Option<String> {
    let units = to_units(data)?;
    let (&last, body) = units.split_last()?;
    if last != 0 {
        return None;
    }
    String::from_utf16(body).ok()
}

fn multi_string(data: &[u8]) -> Option<Vec<String>> {
    let units = to_units(data)?;
    let (&last, body) = units.split_last()?;
    if last != 0 {
        return None;
    }
    let Some((_, strings)) = body.split_last() else {
        return Some(Vec::new());
    };
    strings
        .split(|&unit| unit == 0)
        .map(|text| String::from_utf16(text).ok())
        .collect()
}
