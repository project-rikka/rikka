use std::borrow::Cow;
use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rikka_nt_abi::Guid;
use rikka_xml::Element;
use sha2::{Digest as _, Sha256};

use crate::results::Refusal;

/// What a license says under a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Number(u32),
    Bytes(Vec<u8>),
}

impl Value {
    fn read(element: &Element<'_>) -> Option<Self> {
        let text = element.text();
        match element.name() {
            "infoStr" | "policyStr" => Some(Self::Text(text.into_owned())),
            "infoInt" | "policyInt" => text.parse().ok().map(Self::Number),
            "infoBin" | "policyBin" => {
                let digits: String = text.split_whitespace().collect();
                STANDARD.decode(digits).ok().map(Self::Bytes)
            }
            _ => None,
        }
    }

    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Number(_) | Self::Bytes(_) => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Values(BTreeMap<String, Value>);

impl Values {
    fn collect<'e>(elements: impl Iterator<Item = &'e Element<'e>>) -> Self {
        let named = elements.filter_map(|element| {
            let name = element.attribute("name")?.to_lowercase();
            Some((name, Value::read(element)?))
        });
        Self(named.collect())
    }

    fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(&name.to_lowercase())
    }
}

/// One license.
#[derive(Clone, Debug)]
pub struct License {
    pub id: Guid,
    /// The application it is about.
    pub application: Option<Guid>,
    /// The product it is about, unless it is about an edition or about other
    /// licenses.
    pub product: Option<Guid>,
    /// The edition whose policies it has.
    pub edition: Option<String>,
    pub(crate) priority: u32,
    information: Values,
    policies: Values,
}

impl License {
    fn read(element: &Element<'_>) -> Option<Self> {
        let id = Guid::parse(element.attribute("licenseId")?)?;
        let named = |name: &'static str| {
            let mut all = element.descendants();
            all.find(move |element| element.name() == name)
        };
        let information = Values::collect(element.descendants().filter(|element| {
            let name = element.name();
            name.starts_with("info")
        }));
        let policies = Values::collect(element.descendants().filter(|element| {
            let name = element.name();
            name.starts_with("policy")
        }));
        let identifier = |name| {
            let text = information.get(name).and_then(Value::text)?;
            Guid::parse(text)
        };
        let granted_to = || {
            let application = named("appId")?;
            let mut inner = application.descendants();
            Guid::parse(&inner.find(|element| element.name() == "guid")?.text())
        };
        Some(Self {
            id,
            application: identifier("applicationId").or_else(granted_to),
            product: identifier("productSkuId"),
            edition: named("editionId")
                .and_then(|element| element.attribute("value"))
                .map(str::to_owned),
            priority: named("priority")
                .and_then(|element| element.text().parse().ok())
                .unwrap_or_default(),
            information,
            policies,
        })
    }

    /// What it tells about its product under a name, whose case does not matter.
    #[must_use]
    pub fn information(&self, name: &str) -> Option<&Value> {
        self.information.get(name)
    }

    /// What it has the product do.
    #[must_use]
    pub fn policy(&self, name: &str) -> Option<&Value> {
        self.policies.get(name)
    }
}

/// The licenses a vendor hands over as one.
#[derive(Clone, Debug)]
pub struct LicenseFile {
    /// Says which file it is by what is in it.
    pub id: Guid,
    pub licenses: Vec<License>,
}

fn decoded(bytes: &[u8]) -> Option<Cow<'_, str>> {
    match bytes {
        [0xff, 0xfe, units @ ..] => {
            let (units, rest) = units.as_chunks();
            let units = units.iter().map(|unit| u16::from_le_bytes(*unit));
            let text: Result<String, _> = char::decode_utf16(units).collect();
            text.ok().filter(|_| rest.is_empty()).map(Cow::Owned)
        }
        bytes => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
    }
}

impl LicenseFile {
    /// Which file these bytes are.
    #[must_use]
    pub fn id_of(bytes: &[u8]) -> Guid {
        let digest = Sha256::digest(bytes);
        let mut id = [0; 16];
        id.copy_from_slice(&digest[..16]);
        Guid(id)
    }

    /// Reads the licenses of a file, which is XML. Their signatures are not
    /// checked, as no license here makes a product a licensed one.
    ///
    /// # Errors
    ///
    /// Fails when there are none.
    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        let text = decoded(bytes).ok_or(Refusal::InvalidLicense)?;
        let root = rikka_xml::parse(text.trim_end_matches('\0')).map_err(|error| {
            tracing::debug!(%error, "failed to read license");
            Refusal::InvalidLicense
        })?;
        let licenses: Vec<_> = root
            .descendants()
            .filter(|element| element.name() == "license")
            .filter_map(License::read)
            .collect();
        if licenses.is_empty() {
            return Err(Refusal::InvalidLicense);
        }
        Ok(Self {
            id: Self::id_of(bytes),
            licenses,
        })
    }
}
