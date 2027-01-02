use crate::certificate::{Algorithm, Certificate};
use crate::element::{Element, Elements, tag};
use crate::roots::Roots;
use crate::{Error, Result, Signer};

pub(crate) mod kind {
    pub(crate) const OF_FILE: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x01, 0x04];
    pub(crate) const CATALOG: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x01];
}

const SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
const DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
const NESTED: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02, 0x04, 0x01];
const LONGEST_CHAIN: usize = 8;

#[derive(Clone, Debug)]
pub(crate) struct Message<'a> {
    kind: &'a [u8],
    content: Element<'a>,
    certificates: Vec<Certificate<'a>>,
    issuer: &'a [u8],
    serial: &'a [u8],
    algorithm: Algorithm,
    attributes: Element<'a>,
    signature: &'a [u8],
    others: Option<Element<'a>>,
}

fn attribute<'a>(attributes: Element<'a>, wanted: &[u8]) -> Option<Elements<'a>> {
    attributes.inside().find_map(|attribute| {
        let (name, mut rest) = attribute.named().ok()?;
        let values = rest.next()?;
        (name == wanted).then(|| values.inside())
    })
}

impl<'a> Message<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self> {
        let (name, mut rest) = Elements::of(bytes).expect(tag::SEQUENCE)?.named()?;
        if name != SIGNED_DATA {
            return Err(Error::Damaged);
        }
        let mut data = rest.expect(tag::FIRST)?.inside();
        let mut data = data.expect(tag::SEQUENCE)?.inside();
        data.expect(tag::INTEGER)?;
        data.expect(tag::SET)?;
        let (kind, mut content) = data.expect(tag::SEQUENCE)?.named()?;
        let content = content.expect(tag::FIRST)?.inside().expect(tag::SEQUENCE)?;
        let certificates = data.expect(tag::FIRST)?.inside();
        let certificates = certificates.filter(|element| element.tag == tag::SEQUENCE);
        let certificates = certificates.map(Certificate::of).collect::<Result<_>>()?;
        data.take_if(tag::SECOND);
        let mut signer = data
            .expect(tag::SET)?
            .inside()
            .expect(tag::SEQUENCE)?
            .inside();
        signer.expect(tag::INTEGER)?;
        let mut who = signer.expect(tag::SEQUENCE)?.inside();
        let issuer = who.expect(tag::SEQUENCE)?.whole;
        let serial = who.expect(tag::INTEGER)?.body;
        let (algorithm, _) = signer.expect(tag::SEQUENCE)?.named()?;
        let attributes = signer.expect(tag::FIRST)?;
        signer.expect(tag::SEQUENCE)?;
        let signature = signer.expect(tag::OCTETS)?.body;
        Ok(Self {
            kind,
            content,
            certificates,
            issuer,
            serial,
            algorithm: Algorithm::of_digest(algorithm)?,
            attributes,
            signature,
            others: signer.take_if(tag::SECOND),
        })
    }

    pub(crate) fn confirm(
        &self,
        kind: &[u8],
        says_so: impl FnOnce(Elements<'a>) -> Result<()>,
    ) -> Result<()> {
        if self.kind != kind {
            return Err(Error::Damaged);
        }
        says_so(self.content.inside())?;
        let told = attribute(self.attributes, DIGEST).ok_or(Error::Damaged)?;
        let told = told.clone().expect(tag::OCTETS)?.body;
        if self.algorithm.digest(self.content.body) == told {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }

    pub(crate) fn nested(&self) -> Vec<&'a [u8]> {
        let others = self.others.and_then(|others| attribute(others, NESTED));
        others
            .into_iter()
            .flatten()
            .map(|element| element.whole)
            .collect()
    }

    pub(crate) fn signer(&self, roots: &Roots) -> Result<Signer> {
        let is_signer = |certificate: &&Certificate<'_>| {
            certificate.issuer == self.issuer && certificate.serial == self.serial
        };
        let signer = self.certificates.iter().find(is_signer);
        let signer = signer.ok_or(Error::Damaged)?;
        let mut signed = self.attributes.whole.to_vec();
        signed[0] = tag::SET;
        let digest = self.algorithm.digest(&signed);
        signer.has_signed(&digest, self.algorithm, self.signature)?;
        let mut at = *signer;
        for _ in 0..LONGEST_CHAIN {
            if let Some(root) = roots.issuer_of(&at)? {
                return if root.allows(signer) {
                    Ok(Signer {
                        name: signer.name(),
                        level: root.level_of(signer),
                    })
                } else {
                    Err(Error::WrongPurpose)
                };
            }
            let is_issuer = |other: &&Certificate<'_>| {
                other.subject == at.issuer && at.is_issued_by(other).is_ok()
            };
            let issuer = self.certificates.iter().find(is_issuer);
            at = *issuer.ok_or(Error::NotTrusted)?;
        }
        Err(Error::NotTrusted)
    }
}
