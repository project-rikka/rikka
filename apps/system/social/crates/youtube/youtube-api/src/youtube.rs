use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE;
use rikka_innertube::{Client, Error, Identity, Innertube, Result, answered};
use serde_json::{Value, json};

use crate::model::{
    Account, ChannelId, ChannelPage, Comments, Continuation, Endpoint, Page, PlaylistId,
    PlaylistPage, Rating, Results, Roster, ShortsSequence, Subscription, VideoId, Watch,
};
use crate::notifications::Notifications;
use crate::{browse, channel, comments, items, watch};

const SUGGESTIONS: &str = "https://suggestqueries.google.com/complete/search";
const SEEDLESS_SHORTS: &str = "CA8%3D";
const SHORTS_INPUT: &str = "REEL_WATCH_INPUT_TYPE_SEEDLESS";
const NOTIFICATION_INBOX: &str = "NOTIFICATIONS_MENU_REQUEST_TYPE_INBOX";
pub const WATCH_LATER: &str = "WL";

#[derive(Clone, Debug)]
pub struct YouTube {
    tube: Arc<Innertube>,
}

impl YouTube {
    #[must_use]
    pub fn new(tube: Arc<Innertube>) -> YouTube {
        YouTube { tube }
    }

    #[must_use]
    pub fn innertube(&self) -> &Arc<Innertube> {
        &self.tube
    }

    #[must_use]
    pub fn is_signed_in(&self) -> bool {
        self.tube.is_signed_in()
    }

    async fn call(&self, endpoint: &str, payload: Value) -> Result<Value> {
        self.tube.call(endpoint, Client::Web, payload).await
    }

    pub async fn home(&self) -> Result<Page> {
        self.browse("FEwhat_to_watch", None).await
    }

    pub async fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<Page> {
        let mut payload = json!({ "browseId": browse_id });
        if let Some(params) = params {
            payload["params"] = json!(params);
        }
        let answer = self.call("browse", payload).await?;
        Ok(items::page(&answer, Endpoint::Browse))
    }

    pub async fn more(&self, continuation: &Continuation) -> Result<Page> {
        let answer = self.carry_on(continuation).await?;
        Ok(items::page(&answer, continuation.endpoint))
    }

    async fn carry_on(&self, continuation: &Continuation) -> Result<Value> {
        self.call(
            continuation.endpoint.path(),
            json!({ "continuation": continuation.token }),
        )
        .await
    }

    pub async fn search(&self, query: &str, params: Option<&str>) -> Result<Results> {
        let mut payload = json!({ "query": query });
        if let Some(params) = params {
            payload["params"] = json!(params);
        }
        let answer = self.call("search", payload).await?;
        Ok(browse::results(&answer))
    }

    pub async fn suggestions(&self, query: &str) -> Result<Vec<String>> {
        let locale = self.tube.locale();
        let request = self.tube.http().get(SUGGESTIONS).query(&[
            ("client", "firefox"),
            ("ds", "yt"),
            ("hl", locale.language.as_str()),
            ("gl", locale.region.as_str()),
            ("q", query),
        ]);
        let bytes = answered(request, "suggestions")
            .await?
            .bytes()
            .await
            .map_err(Error::unreachable)?;
        let answer: Value = serde_json::from_slice(&bytes)
            .map_err(|error| Error::Unreadable(format!("suggestions: {error}")))?;
        Ok(answer
            .get(1)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect())
    }

    pub async fn watch(&self, id: &VideoId, playlist: Option<&PlaylistId>) -> Result<Watch> {
        let mut payload = json!({
            "videoId": id.as_str(),
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        if let Some(playlist) = playlist {
            payload["playlistId"] = json!(playlist.as_str());
        }
        let answer = self.call("next", payload).await?;
        Ok(watch::watch(&answer, id))
    }

    pub async fn comments(&self, continuation: &Continuation) -> Result<Comments> {
        let answer = self.carry_on(continuation).await?;
        Ok(comments::comments(&answer))
    }

    pub async fn channel(&self, id: &ChannelId, params: Option<&str>) -> Result<ChannelPage> {
        let mut payload = json!({ "browseId": id.as_str() });
        if let Some(params) = params {
            payload["params"] = json!(params);
        }
        let answer = self.call("browse", payload).await?;
        Ok(channel::channel(&answer, id))
    }

    pub async fn playlist(&self, id: &PlaylistId) -> Result<PlaylistPage> {
        let answer = self
            .call("browse", json!({ "browseId": id.browse_id() }))
            .await?;
        Ok(browse::playlist(&answer, id))
    }

    pub async fn shorts(
        &self,
        from: Option<&ShortsSequence>,
        seed: Option<&VideoId>,
    ) -> Result<ShortsSequence> {
        let params = match (from.and_then(|from| from.continuation.clone()), seed) {
            (Some(token), _) => token,
            (None, Some(seed)) => seeded(seed),
            (None, None) => {
                let answer = self
                    .call(
                        "reel/reel_item_watch",
                        json!({
                            "params": SEEDLESS_SHORTS,
                            "disablePlayerResponse": true,
                            "inputType": SHORTS_INPUT,
                        }),
                    )
                    .await?;
                let seeded = browse::seed(&answer);
                if !seeded.videos.is_empty() || seeded.continuation.is_none() {
                    return Ok(seeded);
                }
                seeded.continuation.unwrap_or_default()
            }
        };
        let answer = self
            .call(
                "reel/reel_watch_sequence",
                json!({ "sequenceParams": params }),
            )
            .await?;
        Ok(browse::sequence(&answer))
    }

    pub async fn account(&self) -> Result<Account> {
        let answer = self
            .tube
            .post(
                "account/account_menu",
                Client::Web,
                json!({}),
                Identity::Account,
            )
            .await?;
        browse::account(&answer)
            .ok_or_else(|| Error::Refused("YouTube reports no signed-in account".into()))
    }

    pub async fn roster(&self) -> Result<Roster> {
        let answer = self
            .tube
            .post(
                "account/accounts_list",
                Client::Web,
                json!({
                    "accountReadMask": {
                        "returnOwner": true,
                        "returnBrandAccounts": true,
                        "returnPersonaAccounts": false,
                    },
                }),
                Identity::Owner,
            )
            .await?;
        Ok(browse::roster(&answer))
    }

    pub async fn subscriptions(&self) -> Result<Vec<Subscription>> {
        let answer = self.call("guide", json!({})).await?;
        Ok(browse::subscriptions(&answer))
    }

    pub async fn subscribe(&self, channel: &ChannelId, subscribed: bool) -> Result<()> {
        let endpoint = match subscribed {
            true => "subscription/subscribe",
            false => "subscription/unsubscribe",
        };
        self.tube
            .post(
                endpoint,
                Client::Web,
                json!({ "channelIds": [channel.as_str()] }),
                Identity::Account,
            )
            .await?;
        Ok(())
    }

    pub async fn watch_later(&self, video: &VideoId, kept: bool) -> Result<()> {
        let action = match kept {
            true => json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video.as_str() }),
            false => json!({
                "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID",
                "removedVideoId": video.as_str(),
            }),
        };
        self.tube
            .post(
                "browse/edit_playlist",
                Client::Web,
                json!({ "playlistId": WATCH_LATER, "actions": [action] }),
                Identity::Account,
            )
            .await?;
        Ok(())
    }

    pub async fn unseen_notifications(&self) -> Result<u32> {
        let answer = self
            .tube
            .post(
                "notification/get_unseen_count",
                Client::Web,
                json!({}),
                Identity::Account,
            )
            .await?;
        Ok(Notifications::unseen_from_response(&answer))
    }

    pub async fn notifications(&self, continuation: Option<&str>) -> Result<Notifications> {
        let mut payload = json!({ "notificationsMenuRequestType": NOTIFICATION_INBOX });
        if let Some(token) = continuation {
            payload["ctoken"] = json!(token);
        }
        let answer = self
            .tube
            .post(
                "notification/get_notification_menu",
                Client::Web,
                payload,
                Identity::Account,
            )
            .await?;
        Ok(Notifications::from_response(&answer))
    }

    pub async fn notification_opened(&self, opening: &str) -> Result<()> {
        self.tube
            .post(
                "notification/record_interactions",
                Client::Web,
                json!({ "serializedRecordNotificationInteractionsRequest": opening }),
                Identity::Account,
            )
            .await?;
        Ok(())
    }

    pub async fn rate(&self, video: &VideoId, rating: Rating) -> Result<()> {
        let endpoint = match rating {
            Rating::Like => "like/like",
            Rating::Dislike => "like/dislike",
            Rating::Indifferent => "like/removelike",
        };
        self.tube
            .post(
                endpoint,
                Client::Web,
                json!({ "target": { "videoId": video.as_str() } }),
                Identity::Account,
            )
            .await?;
        Ok(())
    }
}

fn seeded(seed: &VideoId) -> String {
    let id = seed.as_str().as_bytes();
    let mut message = Vec::with_capacity(id.len() + 2);
    message.push(0x0a);
    message.push(id.len() as u8);
    message.extend_from_slice(id);
    URL_SAFE.encode(message)
}
