use jiff::Timestamp;
use rikka_proton_api::offload;
use serde::Serialize;

use crate::client::DriveClient;
use crate::crypto;
use crate::error::{Error, Result};
use crate::identifier::ShareId;
use crate::role::Role;
use crate::share_keys::ShareKeys;
use crate::sharing::share_url::{ShareUrl, ShareUrlSettings, ShareUrlWire};
use crate::sharing::url_password::{self, Sealing, UrlCrypto};

impl DriveClient {
    pub async fn share_urls(&self, share: &ShareId) -> Result<Vec<ShareUrl>> {
        let urls: Vec<ShareUrlWire> = self
            .api()
            .get(format!("drive/shares/{share}/urls"))
            .send_field_or_default("ShareURLs")
            .await?;
        let client = self.clone();

        offload(move || {
            urls.into_iter()
                .map(|wire| client.decrypt_url(wire))
                .collect()
        })
        .await
    }

    pub async fn create_share_url(
        &self,
        share: &ShareKeys,
        settings: ShareUrlSettings,
    ) -> Result<ShareUrl> {
        let generated = url_password::generate_password();
        let creator = crypto::email(self.keys(), share.address_id())?;
        let sealed = self.sealed_url(share, &generated, &settings).await?;

        let urls_response: ShareUrlWire = self
            .api()
            .post(format!("drive/shares/{}/urls", share.id()))
            .json(&CreateUrlRequest {
                creator_email: &creator,
                sealed: &sealed,
            })
            .send_field("ShareURL")
            .await?;

        Ok(ShareUrl {
            wire: urls_response,
            password: generated,
            custom_password: settings.custom_password,
        })
    }

    async fn sealed_url(
        &self,
        share: &ShareKeys,
        generated: &rikka_proton_pgp::Secret,
        settings: &ShareUrlSettings,
    ) -> Result<UrlCrypto> {
        if settings
            .expires_at
            .is_some_and(|time| time <= Timestamp::now())
        {
            return Err(Error::ExpirationInPast);
        }
        let modulus = self.account().modulus().await?.verify()?;
        let address = crypto::signer(self.keys(), share.address_id())?.public_key();
        let pgp = *self.pgp();
        let session_key = share.session_key().clone();
        let generated = generated.clone();
        let custom = settings.custom_password.clone();
        let role = match settings.editable {
            true => Role::Editor,
            false => Role::Viewer,
        };
        let expiration_time = settings.expires_at;

        offload(move || {
            url_password::sealed(Sealing {
                pgp,
                modulus,
                address,
                session_key: &session_key,
                generated: &generated,
                custom: custom.as_ref(),
                role,
                expiration_time,
            })
        })
        .await
    }

    fn decrypt_url(&self, wire: ShareUrlWire) -> Result<ShareUrl> {
        let address = self
            .keys()
            .address_by_email(&wire.creator)
            .ok_or_else(|| Error::NotOwnAddress(wire.creator.clone()))?;
        let address_keys = self.keys().address_ring(address.id())?;
        let password = crypto::decrypt_text(
            self.pgp(),
            address_keys.private_keys(),
            &wire.password,
            "link password",
        )?;
        let (password, custom_password) = url_password::split(&password, wire.flags);

        Ok(ShareUrl {
            wire,
            password,
            custom_password,
        })
    }
}

#[derive(Debug, Serialize)]
struct CreateUrlRequest<'a> {
    #[serde(rename = "CreatorEmail")]
    creator_email: &'a str,
    #[serde(flatten)]
    sealed: &'a UrlCrypto,
}
