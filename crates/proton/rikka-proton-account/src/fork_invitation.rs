use serde::{Deserialize, Serialize};

use crate::fork_key::ForkKey;

const SIGN_IN_CODE_VERSION: u8 = 0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ForkInvitation {
    pub selector: String,
    pub user_code: String,
}

impl ForkInvitation {
    #[must_use]
    pub fn sign_in_code(&self, key: &ForkKey, child_client_id: &str) -> String {
        format!(
            "{SIGN_IN_CODE_VERSION}:{}:{}:{child_client_id}",
            self.user_code,
            key.to_base64()
        )
    }
}
