use rikka_proton_account::AddressId;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateVaultRequest {
    #[serde(rename = "AddressID")]
    pub(crate) address_id: AddressId,
    pub(crate) content: String,
    pub(crate) content_format_version: i32,
    pub(crate) encrypted_vault_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UpdateVaultRequest {
    pub(crate) content: String,
    pub(crate) content_format_version: i32,
    pub(crate) key_rotation: i64,
}
