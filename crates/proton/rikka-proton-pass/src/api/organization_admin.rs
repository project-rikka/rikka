use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::api::{
    AliasCreateMode, ExportMode, ItemShareMode, SecureLinkMode, ShareMode, VaultCreateMode,
};
use crate::identifier::PausedUrlId;

#[must_use]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct OrganizationUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    share_mode: Option<ShareMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    share_accept_mode: Option<ShareMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_share_mode: Option<ItemShareMode>,
    #[serde(rename = "PublicLinkMode", skip_serializing_if = "Option::is_none")]
    secure_link_mode: Option<SecureLinkMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    force_lock_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    export_mode: Option<ExportMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vault_create_mode: Option<VaultCreateMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias_create_mode: Option<AliasCreateMode>,
}

impl OrganizationUpdate {
    pub fn new() -> OrganizationUpdate {
        OrganizationUpdate::default()
    }

    pub fn share_mode(mut self, mode: ShareMode) -> OrganizationUpdate {
        self.share_mode = Some(mode);
        self
    }

    pub fn share_accept_mode(mut self, mode: ShareMode) -> OrganizationUpdate {
        self.share_accept_mode = Some(mode);
        self
    }

    pub fn item_share_mode(mut self, mode: ItemShareMode) -> OrganizationUpdate {
        self.item_share_mode = Some(mode);
        self
    }

    pub fn secure_link_mode(mut self, mode: SecureLinkMode) -> OrganizationUpdate {
        self.secure_link_mode = Some(mode);
        self
    }

    pub fn force_lock_seconds(mut self, seconds: u64) -> OrganizationUpdate {
        self.force_lock_seconds = Some(seconds);
        self
    }

    pub fn export_mode(mut self, mode: ExportMode) -> OrganizationUpdate {
        self.export_mode = Some(mode);
        self
    }

    pub fn vault_create_mode(mut self, mode: VaultCreateMode) -> OrganizationUpdate {
        self.vault_create_mode = Some(mode);
        self
    }

    pub fn alias_create_mode(mut self, mode: AliasCreateMode) -> OrganizationUpdate {
        self.alias_create_mode = Some(mode);
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreachCounter {
    #[serde(rename = "BreachEmailCount", default)]
    pub emails: i64,
    #[serde(rename = "TotalBreachCount", default)]
    pub breaches: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberItemsReport {
    #[serde(rename = "OwnedVaultCount", default)]
    pub owned_vaults: i64,
    #[serde(rename = "OwnedItemCount", default)]
    pub owned_items: i64,
    #[serde(rename = "AccessibleItemCount", default)]
    pub accessible_items: i64,
    #[serde(rename = "AccessibleVaultCount", default)]
    pub accessible_vaults: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MonitorReport {
    #[serde(default)]
    pub reused_passwords: u32,
    #[serde(rename = "Inactive2FA", default)]
    pub inactive_two_factor: u32,
    #[serde(default)]
    pub excluded_items: u32,
    #[serde(default)]
    pub weak_passwords: u32,
    #[serde(default)]
    pub compromised_passwords: u32,
}

impl MonitorReport {
    #[must_use]
    pub fn new() -> MonitorReport {
        MonitorReport::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct StoredMonitorReport {
    #[serde(flatten)]
    pub counts: MonitorReport,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub report_time: Timestamp,
    #[serde(default)]
    pub client_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberReport {
    #[serde(rename = "PrimaryEmail", default)]
    pub primary_email: String,
    #[serde(rename = "CustomEmailBreachCount", default)]
    pub custom_email_breaches: BreachCounter,
    #[serde(rename = "AddressBreachCount", default)]
    pub address_breaches: BreachCounter,
    #[serde(rename = "ItemsReport", default)]
    pub items: MemberItemsReport,
    #[serde(rename = "MonitorReport", default)]
    pub monitor: Option<StoredMonitorReport>,
    #[serde(
        rename = "LastActivityTime",
        default,
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub last_activity_time: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseValues {
    #[serde(rename = "AutofillEnabled", default)]
    pub autofill: bool,
    #[serde(rename = "Autofill2faEnabled", default)]
    pub autofill_two_factor: bool,
    #[serde(rename = "AutofillAutosuggestEnabled", default)]
    pub autosuggest: bool,
    #[serde(rename = "AutosaveEnabled", default)]
    pub autosave: bool,
    #[serde(rename = "PasskeysEnabled", default)]
    pub passkeys: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PausedUrl {
    #[serde(rename = "EntryID")]
    pub id: PausedUrlId,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub values: PauseValues,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
}
