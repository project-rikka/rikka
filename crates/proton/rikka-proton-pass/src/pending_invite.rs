use std::fmt;

use crate::api::UserInviteResponse;
use crate::content::Vault;

#[derive(Clone)]
pub struct PendingInvite {
    pub response: UserInviteResponse,
    pub vault: Option<Vault>,
}

impl fmt::Debug for PendingInvite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingInvite")
            .field("token", &self.response.token)
            .field("target", &self.response.target)
            .field("decrypted", &self.vault.is_some())
            .finish_non_exhaustive()
    }
}
