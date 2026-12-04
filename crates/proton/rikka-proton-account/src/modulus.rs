use rikka_proton_pgp::Modulus;
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedModulus {
    #[serde(rename = "ModulusID")]
    pub id: String,
    #[serde(rename = "Modulus")]
    pub value: String,
}

impl SignedModulus {
    pub fn verify(&self) -> Result<Modulus> {
        Ok(Modulus::from_signed(&self.value)?.with_id(&self.id))
    }
}
