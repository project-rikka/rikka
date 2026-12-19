use bilibili_api::sign::correspond_path;
use bilibili_api::{Credentials, Error, Request, Result, refresh_csrf};
use serde_json::Value;

use crate::runtime::{now, now_millis};
use crate::session::Session;

impl Session {
    pub(crate) async fn refresh_if_needed(&self) -> Result<()> {
        let Some(credentials) = self.credentials() else {
            return Ok(());
        };
        let info = self.data(&Request::cookie_info()).await?;
        if !info
            .get("refresh")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Ok(());
        }
        if let Some(tokens) = &credentials.tokens {
            let data = self
                .data(&Request::refresh_tokens(&tokens.access, &tokens.refresh))
                .await?;
            let mut renewed = Credentials::from_token_answer(&data, now())?;
            renewed.web_refresh = credentials.web_refresh.clone();
            self.replace(renewed);
            return Ok(());
        }
        let Some(previous) = credentials.web_refresh.clone() else {
            return Ok(());
        };
        let timestamp = info
            .get("timestamp")
            .and_then(Value::as_u64)
            .unwrap_or_else(now_millis);
        let html = self
            .text(&Request::correspond(&correspond_path(timestamp)?))
            .await?;
        let token = refresh_csrf(&html)
            .ok_or_else(|| Error::Unreadable("the refresh page carries no token".to_owned()))?;
        let data = self
            .data(&Request::refresh_cookie(&token, &previous))
            .await?;
        let renewed = data
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| Error::Unreadable("no renewed refresh token".to_owned()))?;
        if let Some(mut credentials) = self.credentials() {
            credentials.web_refresh = Some(renewed.to_owned());
            self.replace(credentials);
        }
        self.data(&Request::confirm_refresh(&previous)).await?;
        Ok(())
    }
}
