use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::Front;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationPlayer {
    pub actor: ActorId,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub start_time: Option<f64>,
    #[serde(default)]
    pub current_time: Option<f64>,
    #[serde(default)]
    pub play_state: String,
    #[serde(default = "unit")]
    pub playback_rate: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub delay: f64,
    #[serde(default)]
    pub end_delay: f64,
    #[serde(default)]
    pub iteration_count: Option<f64>,
    #[serde(default)]
    pub iteration_start: f64,
    #[serde(default)]
    pub fill: String,
    #[serde(default)]
    pub easing: String,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub animation_timing_function: Option<String>,
    #[serde(default)]
    pub is_running_on_compositor: bool,
    #[serde(default)]
    pub properties: Vec<Value>,
    #[serde(default)]
    pub document_current_time: Option<f64>,
    #[serde(default)]
    pub created_time: f64,
    #[serde(default, rename = "animationTargetNodeActorID")]
    pub target: Option<ActorId>,
}

fn unit() -> f64 {
    1.0
}

impl AnimationPlayer {
    #[must_use]
    pub fn total_duration(&self) -> Option<f64> {
        let duration = self.duration?;
        let iterations = self.iteration_count?;
        Some(self.delay + duration * iterations + self.end_delay)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnimationChange {
    Added(Box<AnimationPlayer>),
    Removed(ActorId),
}

impl AnimationChange {
    #[must_use]
    pub fn from_event(packet: &Value) -> Vec<AnimationChange> {
        packet
            .get("changes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|change| {
                let player = change.get("player")?;
                match change.get("type")?.as_str()? {
                    "added" => serde_json::from_value(player.clone())
                        .ok()
                        .map(|player| AnimationChange::Added(Box::new(player))),
                    "removed" => Some(AnimationChange::Removed(ActorId::from(
                        player.get("actor")?.as_str()?,
                    ))),
                    _ => None,
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Animations(Front);

impl Animations {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Animations {
        Animations(Front::new(client, actor))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn set_walker(
        &self,
        walker: &ActorId,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("setWalkerActor", json!({ "walker": walker }))
    }

    pub fn players(
        &self,
        node: &ActorId,
    ) -> impl Future<Output = Result<Vec<AnimationPlayer>>> + Send + 'static + use<> {
        self.0.field(
            "getAnimationPlayersForNode",
            json!({ "actorID": node }),
            "players",
        )
    }

    pub fn pause(
        &self,
        players: &[ActorId],
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("pauseSome", json!({ "players": players }))
    }

    pub fn play(
        &self,
        players: &[ActorId],
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("playSome", json!({ "players": players }))
    }

    pub fn set_current_time(
        &self,
        players: &[ActorId],
        time: f64,
        pause: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "setCurrentTimes",
            json!({ "players": players, "time": time, "shouldPause": pause }),
        )
    }

    pub fn state(
        &self,
        player: &ActorId,
    ) -> impl Future<Output = Result<AnimationPlayer>> + Send + 'static + use<> {
        let reply = Front::new(self.0.client(), player.clone()).field::<Value>(
            "getCurrentState",
            json!({}),
            "data",
        );
        let actor = player.clone();
        async move {
            let mut data = reply.await?;
            data["actor"] = json!(actor);
            serde_json::from_value(data)
                .map_err(|error| crate::error::Error::malformed(&actor, error))
        }
    }
}
