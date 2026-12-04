use std::fmt;

use crate::api::GroupInviteResponse;
use crate::content::Vault;

#[derive(Clone)]
pub struct PendingGroupInvite {
    pub response: GroupInviteResponse,
    pub vault: Option<Vault>,
}

impl fmt::Debug for PendingGroupInvite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingGroupInvite")
            .field("token", &self.response.token)
            .field("group", &self.response.group_id)
            .field("decrypted", &self.vault.is_some())
            .finish_non_exhaustive()
    }
}
