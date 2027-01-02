use std::fmt;

use rikka_nt_abi::NtStatus;

use crate::registry::{Key, Registry, stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
    Any,
    Driver,
    Hardware(u16),
    Compatible(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Match {
    inf: String,
    model: Model,
    configuration: Option<u8>,
}

impl Match {
    const NO_CONFIGURATION: u8 = u8::MAX;

    fn stored(inf: String, bytes: &[u8]) -> Option<Self> {
        let (model, configuration) = match *bytes {
            [] => (Model::Any, Self::NO_CONFIGURATION),
            [kind, configuration, low, high] => {
                let place = u16::from_le_bytes([low, high]);
                let model = match kind {
                    0 => Model::Any,
                    1 => Model::Driver,
                    2 => Model::Hardware(place),
                    3 => Model::Compatible(place),
                    _ => return None,
                };
                (model, configuration)
            }
            _ => return None,
        };
        Some(Self {
            inf,
            model,
            configuration: (configuration != Self::NO_CONFIGURATION).then_some(configuration),
        })
    }

    fn parse(text: &str) -> Self {
        let number = |digits: &str| u32::from_str_radix(digits, 16).unwrap_or(0);
        let short = |number: u32| u16::try_from(number).unwrap_or(u16::MAX);
        let mut parts = text.split('\\');
        let inf = parts.next().unwrap_or_default().to_owned();
        let model = parts.next().map_or(Model::Any, |model| {
            if let Some(place) = model.strip_prefix('*') {
                return Model::Compatible(short(number(place)));
            }
            number(model)
                .checked_sub(1)
                .map_or(Model::Driver, |place| Model::Hardware(short(place)))
        });
        let configuration = parts
            .next()
            .map(|digits| u8::try_from(number(digits)).unwrap_or(u8::MAX))
            .filter(|configuration| *configuration != Self::NO_CONFIGURATION);
        Self {
            inf,
            model,
            configuration,
        }
    }

    fn bytes(&self) -> Option<[u8; 4]> {
        let (kind, place) = match self.model {
            Model::Any => return None,
            Model::Driver => (1, 0),
            Model::Hardware(place) => (2, place),
            Model::Compatible(place) => (3, place),
        };
        let [low, high] = place.to_le_bytes();
        let configuration = self.configuration.unwrap_or(Self::NO_CONFIGURATION);
        Some([kind, configuration, low, high])
    }
}

impl fmt::Display for Match {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.inf)?;
        match self.model {
            Model::Any => return Ok(()),
            Model::Driver => to.write_str("\\0")?,
            Model::Hardware(place) => write!(to, "\\{:X}", u32::from(place) + 1)?,
            Model::Compatible(place) => write!(to, "\\*{place:X}")?,
        }
        match self.configuration {
            Some(configuration) => write!(to, "\\{configuration:X}"),
            None => Ok(()),
        }
    }
}

fn known(id: &Key) -> impl Iterator<Item = Match> {
    let named = id
        .values()
        .into_iter()
        .filter(|value| !value.name.is_empty());
    named.filter_map(|value| Match::stored(value.name, &value.data))
}

pub(super) fn infs(id: &Key) -> Vec<String> {
    known(id).map(|found| found.inf).collect()
}

pub(super) fn all(id: &Key) -> Vec<String> {
    known(id).map(|found| found.to_string()).collect()
}

pub(super) fn replace(registry: &Registry, id: &Key, texts: &[String]) -> Result<(), NtStatus> {
    let wanted: Vec<Match> = texts.iter().map(|text| Match::parse(text)).collect();
    for inf in infs(id) {
        if !wanted.iter().any(|it| it.inf.eq_ignore_ascii_case(&inf)) {
            registry.delete_value(id, inf)?;
        }
    }
    for it in wanted {
        let (kind, bytes) = match it.bytes() {
            Some(bytes) => (stored::BYTES, bytes.to_vec()),
            None => (stored::NOTHING, Vec::new()),
        };
        registry.set_value(id, it.inf, kind, bytes)?;
    }
    Ok(())
}
