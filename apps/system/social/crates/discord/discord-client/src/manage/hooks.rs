use discord_core::{
    ChannelId, ImageUpload, Integration, IntegrationId, InviteRequest, SpaceId, SpaceInvite,
    Webhook, WebhookId,
};
use discord_translate as translate;
use discord_wire as wire;
use rikka_net::Method;
use serde_json::{Map, Value, json};

use super::image;
use crate::client::Client;

fn invites(invites: Vec<wire::Invite>) -> Vec<SpaceInvite> {
    invites.iter().map(translate::invite).collect()
}

fn webhooks(hooks: Vec<wire::Webhook>) -> Vec<Webhook> {
    hooks.iter().map(translate::webhook).collect()
}

impl Client {
    pub async fn space_invites(&self, space: &SpaceId) -> discord_core::Result<Vec<SpaceInvite>> {
        self.fetch(format!("/guilds/{space}/invites"), invites)
            .await
    }

    pub async fn channel_invites(
        &self,
        channel: &ChannelId,
    ) -> discord_core::Result<Vec<SpaceInvite>> {
        self.fetch(format!("/channels/{channel}/invites"), invites)
            .await
    }

    pub async fn create_invite(
        &self,
        channel: &ChannelId,
        request: InviteRequest,
    ) -> discord_core::Result<SpaceInvite> {
        let body = json!({
            "max_age": request.age.seconds(),
            "max_uses": request.max_uses,
            "temporary": request.temporary,
            "flags": 0,
            "target_type": null,
            "target_user_id": null,
            "target_application_id": null,
        });
        self.exchange(
            Method::POST,
            format!("/channels/{channel}/invites"),
            move |request| {
                request
                    .context(&json!({ "location": "Guild Header" }))
                    .json(body)
            },
            |invite: wire::Invite| Ok(translate::invite(&invite)),
        )
        .await
    }

    pub async fn revoke_invite(&self, code: &str) -> discord_core::Result<()> {
        self.remove(format!("/invites/{code}")).await
    }

    pub async fn space_webhooks(&self, space: &SpaceId) -> discord_core::Result<Vec<Webhook>> {
        self.fetch(format!("/guilds/{space}/webhooks"), webhooks)
            .await
    }

    pub async fn channel_webhooks(
        &self,
        channel: &ChannelId,
    ) -> discord_core::Result<Vec<Webhook>> {
        self.fetch(format!("/channels/{channel}/webhooks"), webhooks)
            .await
    }

    pub async fn create_webhook(
        &self,
        channel: &ChannelId,
        name: &str,
    ) -> discord_core::Result<Webhook> {
        self.submit(
            Method::POST,
            format!("/channels/{channel}/webhooks"),
            json!({ "name": name }),
            |hook: wire::Webhook| translate::webhook(&hook),
        )
        .await
    }

    pub async fn edit_webhook(
        &self,
        hook: &WebhookId,
        name: &str,
        channel: &ChannelId,
        avatar: Option<Option<ImageUpload>>,
    ) -> discord_core::Result<Webhook> {
        let mut body = Map::new();
        body.insert("name".to_owned(), json!(name.trim()));
        body.insert("channel_id".to_owned(), json!(channel.to_string()));
        if let Some(avatar) = avatar {
            body.insert("avatar".to_owned(), image(avatar.as_ref()));
        }
        self.submit(
            Method::PATCH,
            format!("/webhooks/{hook}"),
            Value::Object(body),
            |hook: wire::Webhook| translate::webhook(&hook),
        )
        .await
    }

    pub async fn delete_webhook(&self, hook: &WebhookId) -> discord_core::Result<()> {
        self.remove(format!("/webhooks/{hook}")).await
    }

    pub async fn integrations(&self, space: &SpaceId) -> discord_core::Result<Vec<Integration>> {
        self.exchange(
            Method::GET,
            format!("/guilds/{space}/integrations"),
            |request| request.query("include_applications", true),
            |integrations: Vec<wire::Integration>| {
                Ok(integrations.iter().map(translate::integration).collect())
            },
        )
        .await
    }

    pub async fn remove_integration(
        &self,
        space: &SpaceId,
        integration: &IntegrationId,
    ) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/integrations/{integration}"))
            .await
    }
}
