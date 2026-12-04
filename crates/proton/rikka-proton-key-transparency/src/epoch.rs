use rikka_certificate_transparency::LogList;
use rikka_proton_api::wire_enum;
use rikka_proton_pgp::sha256;
use serde::{Deserialize, Serialize};

use crate::certificate::EpochCertificate;
use crate::failure::Failure;
use crate::merkle::{self, HASH_LENGTH};
use crate::realm::Realm;

const CHAIN_VERSION: u32 = 1;

wire_enum! {
    pub enum CertificateIssuer {
        LetsEncrypt = 0,
        ZeroSsl = 1,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Epoch {
    #[serde(rename = "EpochID")]
    pub id: u32,
    pub tree_hash: String,
    pub chain_hash: String,
    #[serde(rename = "PrevChainHash", default)]
    pub previous_chain_hash: String,
    pub certificate: String,
    pub certificate_issuer: CertificateIssuer,
    pub certificate_time: u64,
    #[serde(default)]
    pub claimed_time: u64,
}

impl Epoch {
    pub fn verify(&self, realm: &Realm, log_list: &LogList, time: u64) -> Result<u64, Failure> {
        self.verify_chain_hash()?;
        let certificate = EpochCertificate::parse(&self.certificate)?;
        let expected = self.alternative_name(realm);
        let found = certificate.alternative_name();
        if found.as_deref() != Some(expected.as_str()) {
            return Err(Failure::AlternativeNameMismatch { expected, found });
        }
        certificate.verify(self.certificate_issuer, log_list, time)?;
        Ok(certificate.not_before())
    }

    fn verify_chain_hash(&self) -> Result<(), Failure> {
        let tree = merkle::decode_hash(&self.tree_hash).ok_or(Failure::MalformedEpoch)?;
        let chain = merkle::decode_hash(&self.chain_hash).ok_or(Failure::MalformedEpoch)?;
        let mut input = rikka_types::hex::decode(&self.previous_chain_hash)
            .map_err(|_| Failure::MalformedEpoch)?;
        input.extend_from_slice(&tree);
        if sha256(&input) == chain {
            Ok(())
        } else {
            Err(Failure::ChainHashMismatch)
        }
    }

    fn alternative_name(&self, realm: &Realm) -> String {
        let (first, second) = self.chain_hash.split_at(HASH_LENGTH);
        format!(
            "{first}.{second}.{}.{}.{CHAIN_VERSION}.{}",
            self.certificate_time,
            self.id,
            realm.domain()
        )
    }
}
