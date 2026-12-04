use rikka_proton_api::offload;
use rikka_proton_pgp::{KeyRing, LockedKey, Pgp, PrivateKey, SecretBytes};
use serde::Deserialize;

use crate::account::Account;
use crate::account_keys::AccountKeys;
use crate::error::{Error, Result};
use crate::key_token::KeyToken;

const ORGANIZATION_KEYS_PATH: &str = "core/v4/organizations/keys";
pub(crate) const ORGANIZATION_TOKEN_CONTEXT: &str = "account.key-token.organization";

impl Account {
    pub async fn organization_key(&self, keys: &AccountKeys) -> Result<PrivateKey> {
        let key_response: OrganizationKeyResponse =
            self.api().get(ORGANIZATION_KEYS_PATH).send().await?;
        let pgp = *self.pgp();
        let user_keys = keys.user_keys().clone();
        let passphrase = keys.passphrase().cloned();

        offload(move || key_response.unlock(&pgp, &user_keys, passphrase.as_ref())).await
    }
}

#[derive(Debug, Deserialize)]
struct OrganizationKeyResponse {
    #[serde(rename = "PrivateKey", default)]
    private_key: Option<String>,
    #[serde(rename = "LegacyPrivateKey", default)]
    legacy_private_key: Option<String>,
    #[serde(rename = "Token", default)]
    token: Option<String>,
    #[serde(rename = "Signature", default)]
    signature: Option<String>,
    #[serde(rename = "Passwordless", default)]
    passwordless: bool,
}

impl OrganizationKeyResponse {
    fn unlock(
        &self,
        pgp: &Pgp,
        user_keys: &KeyRing,
        passphrase: Option<&SecretBytes>,
    ) -> Result<PrivateKey> {
        if let Some(legacy) = &self.legacy_private_key {
            let passphrase = passphrase.ok_or(Error::NoPassphrase)?;
            return Ok(LockedKey::import(legacy)?.unlock(passphrase)?);
        }
        let armored = self
            .private_key
            .as_deref()
            .ok_or(Error::NoOrganizationKey)?;

        let secret = match (&self.token, &self.signature) {
            (Some(token), Some(signature)) => KeyToken::new(token, signature)
                .context(ORGANIZATION_TOKEN_CONTEXT)
                .open(pgp, user_keys)?,
            _ if self.passwordless => return Err(Error::NoOrganizationKey),
            _ => passphrase.ok_or(Error::NoPassphrase)?.clone(),
        };

        Ok(LockedKey::import(armored)?.unlock(&secret)?)
    }
}
