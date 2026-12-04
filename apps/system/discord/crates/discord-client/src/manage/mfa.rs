use discord_core::{MfaChallenge, MfaMethod};
use discord_wire as wire;
use rikka_net::Method;
use serde_json::json;

use crate::client::Client;

impl Client {
    pub async fn send_mfa_sms(&self, challenge: &MfaChallenge) -> discord_core::Result<()> {
        self.command(
            Method::POST,
            "/auth/mfa/sms/send".to_owned(),
            json!({ "ticket": challenge.ticket }),
        )
        .await
    }

    pub async fn finish_mfa(
        &self,
        challenge: &MfaChallenge,
        method: MfaMethod,
        code: &str,
    ) -> discord_core::Result<()> {
        let ticket = challenge.ticket.clone();
        let data = match method {
            MfaMethod::Password => code.to_owned(),
            MfaMethod::Totp | MfaMethod::Sms | MfaMethod::Backup => {
                code.trim().replace([' ', '-'], "")
            }
        };
        self.work(move |session| async move {
            let token: wire::MfaToken = session
                .rest()
                .post("/mfa/finish")
                .json(json!({ "ticket": ticket, "mfa_type": method.name(), "data": data }))
                .parse()
                .await?;
            session.rest().elevate(token.token);
            Ok(())
        })
        .await
    }
}
