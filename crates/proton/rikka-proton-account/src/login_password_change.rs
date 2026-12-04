use rikka_proton_pgp::Secret;
use serde::Serialize;

use crate::error::Result;
use crate::reauthenticated_request::ReauthenticatedRequest;
use crate::reauthentication::reauthenticated;
use crate::settings::UserSettings;
use crate::verifier::{self, Verifier};

#[must_use]
#[derive(Debug)]
pub struct LoginPasswordChange {
    request: ReauthenticatedRequest,
    new_password: Secret,
}

reauthenticated!(LoginPasswordChange, request.reauthentication);

impl LoginPasswordChange {
    pub fn new_password(mut self, password: impl Into<String>) -> Self {
        self.new_password = Secret::new(password);
        self
    }

    pub fn keep_password_scope(mut self) -> Self {
        self.request.keep_password_scope();
        self
    }

    pub async fn execute(mut self) -> Result<UserSettings> {
        let auth = verifier::generate(self.request.account(), &self.new_password).await?;

        self.request.extend(&AuthRequest { auth })?;
        self.request.send_field_or_default("UserSettings").await
    }
}

#[derive(Debug, Serialize)]
struct AuthRequest {
    #[serde(rename = "Auth")]
    auth: Verifier,
}
