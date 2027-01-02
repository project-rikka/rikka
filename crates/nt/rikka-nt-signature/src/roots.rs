use crate::certificate::Certificate;
use crate::{Result, SigningLevel};

mod purpose {
    pub(super) const CODE: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x03];
    pub(super) const HARDWARE: &[u8] =
        &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x03, 0x05];
    pub(super) const WINDOWS: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x03, 0x06];
    pub(super) const WINDOWS_CORE: &[u8] =
        &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x03, 0x17];
    pub(super) const STORE: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x4c, 0x03, 0x01];
}

#[derive(Clone, Debug)]
pub(crate) struct Root {
    bytes: Vec<u8>,
    purposes: &'static [&'static [u8]],
    is_of_microsoft: bool,
}

impl Root {
    pub(crate) fn allows(&self, signer: &Certificate<'_>) -> bool {
        signer
            .purposes()
            .any(|purpose| self.purposes.contains(&purpose))
    }

    pub(crate) fn level_of(&self, signer: &Certificate<'_>) -> SigningLevel {
        const LEVELS: [(&[u8], SigningLevel); 3] = [
            (purpose::WINDOWS_CORE, SigningLevel::WindowsCore),
            (purpose::WINDOWS, SigningLevel::Windows),
            (purpose::STORE, SigningLevel::Store),
        ];
        if !self.is_of_microsoft {
            return SigningLevel::Authenticode;
        }
        let has = |wanted: &[u8]| signer.purposes().any(|purpose| purpose == wanted);
        if has(purpose::HARDWARE) && !has(purpose::WINDOWS) {
            return SigningLevel::Authenticode;
        }
        let named = LEVELS.into_iter().find(|(purpose, _)| has(purpose));
        named.map_or(SigningLevel::Microsoft, |(_, level)| level)
    }
}

/// The certificates every good signature leads to.
#[derive(Clone, Debug)]
pub struct Roots(Vec<Root>);

const PRODUCTS: [&[u8]; 3] = [
    include_bytes!("../roots/root-2010.der"),
    include_bytes!("../roots/root-2011.der"),
    include_bytes!("../roots/root-2001.der"),
];

impl Roots {
    fn of_products(purposes: &'static [&'static [u8]]) -> Vec<Root> {
        let root = |bytes: &[u8]| Root {
            bytes: bytes.to_vec(),
            purposes,
            is_of_microsoft: true,
        };
        PRODUCTS.into_iter().map(root).collect()
    }

    /// The roots that vouch for drivers: those of Microsoft that sign Windows
    /// and what passed the tests for hardware, and the one that vouched for
    /// other authorities before that.
    #[must_use]
    pub fn of_drivers() -> Self {
        let mut roots = Self::of_products(&[purpose::HARDWARE, purpose::WINDOWS]);
        roots.push(Root {
            bytes: include_bytes!("../roots/code-verification-root.der").to_vec(),
            purposes: &[purpose::CODE],
            is_of_microsoft: false,
        });
        Self(roots)
    }

    /// The roots that vouch for programs of Microsoft.
    #[must_use]
    pub fn of_programs() -> Self {
        Self(Self::of_products(&[purpose::CODE, purpose::WINDOWS]))
    }

    /// One root of one's own, which vouches for whoever signs hardware.
    #[must_use]
    pub fn single(certificate: Vec<u8>) -> Self {
        Self(vec![Root {
            bytes: certificate,
            purposes: &[purpose::HARDWARE],
            is_of_microsoft: false,
        }])
    }

    pub(crate) fn issuer_of(&self, certificate: &Certificate<'_>) -> Result<Option<&Root>> {
        for root in &self.0 {
            let own = Certificate::parse(&root.bytes)?;
            if own.subject == certificate.issuer && certificate.is_issued_by(&own).is_ok() {
                return Ok(Some(root));
            }
        }
        Ok(None)
    }
}
