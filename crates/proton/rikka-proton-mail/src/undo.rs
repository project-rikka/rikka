use serde::Serialize;

use crate::client::MailClient;
use crate::error::Result;
use crate::outcome::UndoToken;

const UNDO: &str = "mail/v4/undoactions";

impl MailClient {
    pub async fn undo(&self, token: &UndoToken) -> Result<()> {
        self.api()
            .post(UNDO)
            .json(&UndoRequest {
                token: token.token(),
            })
            .send_unit()
            .await?;
        Ok(())
    }
}

#[derive(Serialize)]
struct UndoRequest<'a> {
    #[serde(rename = "Token")]
    token: &'a str,
}
