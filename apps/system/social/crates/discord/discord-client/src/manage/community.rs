use discord_core::{
    AutomodRule, Emoji, Onboarding, OnboardingMode, RuleAction, RuleId, SpaceId, Template, Vanity,
    WelcomeScreen, Widget,
};
use discord_translate as translate;
use discord_wire as wire;
use discord_wire::{automod_action, onboarding_mode, prompt_kind};
use rikka_net::Method;
use serde_json::{Value, json};

use super::snowflakes;
use crate::client::Client;
use crate::error::{Error, Result};

fn rule_body(rule: &AutomodRule) -> Value {
    let actions: Vec<Value> = rule
        .actions
        .iter()
        .map(|action| match action {
            RuleAction::Block { message } => json!({
                "type": automod_action::BLOCK,
                "metadata": { "custom_message": message.as_deref().unwrap_or_default() },
            }),
            RuleAction::Alert { channel } => json!({
                "type": automod_action::ALERT,
                "metadata": { "channel_id": channel.to_string() },
            }),
            RuleAction::Timeout { seconds } => json!({
                "type": automod_action::TIMEOUT,
                "metadata": { "duration_seconds": seconds },
            }),
            RuleAction::BlockInteractions => {
                json!({ "type": automod_action::BLOCK_INTERACTIONS, "metadata": {} })
            }
        })
        .collect();
    let data = &rule.data;
    json!({
        "name": rule.name,
        "event_type": rule.trigger.event(),
        "trigger_type": rule.trigger.code(),
        "trigger_metadata": {
            "keyword_filter": data.keywords,
            "regex_patterns": data.patterns,
            "presets": data.presets.iter().map(|preset| preset.code()).collect::<Vec<_>>(),
            "allow_list": data.allowed,
            "mention_total_limit": data.mention_limit,
            "mention_raid_protection_enabled": data.raid_protection,
        },
        "actions": actions,
        "enabled": rule.enabled,
        "exempt_roles": snowflakes(&rule.exempt_roles),
        "exempt_channels": snowflakes(&rule.exempt_channels),
    })
}

fn onboarding_body(onboarding: &Onboarding) -> Value {
    let prompts: Vec<Value> = onboarding
        .prompts
        .iter()
        .map(|prompt| {
            let options: Vec<Value> = prompt
                .options
                .iter()
                .map(|option| {
                    json!({
                        "id": option.id,
                        "title": option.title,
                        "description": option.description,
                        "emoji_id": option.emoji.as_ref().and_then(|emoji| emoji.id).map(|id| id.to_string()),
                        "emoji_name": option.emoji.as_ref().map(|emoji| emoji.name.clone()),
                        "emoji_animated": option.emoji.as_ref().is_some_and(Emoji::is_animated),
                        "channel_ids": snowflakes(&option.channels),
                        "role_ids": snowflakes(&option.roles),
                    })
                })
                .collect();
            json!({
                "id": prompt.id,
                "type": match prompt.dropdown {
                    true => prompt_kind::DROPDOWN,
                    false => prompt_kind::MULTIPLE_CHOICE,
                },
                "title": prompt.title,
                "options": options,
                "single_select": prompt.single_select,
                "required": prompt.required,
                "in_onboarding": prompt.in_onboarding,
            })
        })
        .collect();
    json!({
        "prompts": prompts,
        "default_channel_ids": snowflakes(&onboarding.default_channels),
        "enabled": onboarding.enabled,
        "mode": match onboarding.mode {
            OnboardingMode::Default => onboarding_mode::DEFAULT,
            OnboardingMode::Advanced => onboarding_mode::ADVANCED,
        },
    })
}

fn automod_rule(rule: wire::AutomodRule) -> Result<AutomodRule> {
    translate::automod_rule(&rule)
        .ok_or_else(|| Error::Unreadable("Discord answered with an unknown rule".into()))
}

impl Client {
    pub async fn automod_rules(&self, space: &SpaceId) -> discord_core::Result<Vec<AutomodRule>> {
        self.fetch(
            format!("/guilds/{space}/auto-moderation/rules"),
            |rules: Vec<wire::AutomodRule>| {
                rules.iter().filter_map(translate::automod_rule).collect()
            },
        )
        .await
    }

    pub async fn save_automod_rule(
        &self,
        space: &SpaceId,
        rule: &AutomodRule,
    ) -> discord_core::Result<AutomodRule> {
        let (method, path) = match rule.id {
            Some(id) => (
                Method::PATCH,
                format!("/guilds/{space}/auto-moderation/rules/{id}"),
            ),
            None => (
                Method::POST,
                format!("/guilds/{space}/auto-moderation/rules"),
            ),
        };
        let body = rule_body(rule);
        self.exchange(
            method,
            path,
            move |request| request.json(body),
            automod_rule,
        )
        .await
    }

    pub async fn delete_automod_rule(
        &self,
        space: &SpaceId,
        rule: &RuleId,
    ) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/auto-moderation/rules/{rule}"))
            .await
    }

    pub async fn welcome_screen(
        &self,
        space: &SpaceId,
        enabled: bool,
    ) -> discord_core::Result<WelcomeScreen> {
        self.fetch(
            format!("/guilds/{space}/welcome-screen"),
            move |screen: wire::WelcomeScreen| translate::welcome_screen(&screen, enabled),
        )
        .await
    }

    pub async fn save_welcome_screen(
        &self,
        space: &SpaceId,
        screen: &WelcomeScreen,
    ) -> discord_core::Result<()> {
        let channels: Vec<Value> = screen
            .channels
            .iter()
            .map(|entry| {
                json!({
                    "channel_id": entry.channel.to_string(),
                    "description": entry.description,
                    "emoji_id": entry.emoji.as_ref().and_then(|emoji| emoji.id).map(|id| id.to_string()),
                    "emoji_name": entry.emoji.as_ref().map(|emoji| emoji.name.clone()),
                })
            })
            .collect();
        let body = json!({
            "enabled": screen.enabled,
            "description": screen.description,
            "welcome_channels": channels,
        });
        self.command(
            Method::PATCH,
            format!("/guilds/{space}/welcome-screen"),
            body,
        )
        .await
    }

    pub async fn onboarding(&self, space: &SpaceId) -> discord_core::Result<Onboarding> {
        self.fetch(
            format!("/guilds/{space}/onboarding"),
            |onboarding: wire::Onboarding| translate::onboarding(&onboarding),
        )
        .await
    }

    pub async fn save_onboarding(
        &self,
        space: &SpaceId,
        onboarding: &Onboarding,
    ) -> discord_core::Result<Onboarding> {
        self.submit(
            Method::PUT,
            format!("/guilds/{space}/onboarding"),
            onboarding_body(onboarding),
            |saved: wire::Onboarding| translate::onboarding(&saved),
        )
        .await
    }

    pub async fn widget(&self, space: &SpaceId) -> discord_core::Result<Widget> {
        self.fetch(format!("/guilds/{space}/widget"), |widget: wire::Widget| {
            translate::widget(&widget)
        })
        .await
    }

    pub async fn save_widget(&self, space: &SpaceId, widget: &Widget) -> discord_core::Result<()> {
        let body = json!({
            "enabled": widget.enabled,
            "channel_id": widget.channel.map(|id| id.to_string()),
        });
        self.command(Method::PATCH, format!("/guilds/{space}/widget"), body)
            .await
    }

    pub async fn templates(&self, space: &SpaceId) -> discord_core::Result<Vec<Template>> {
        self.fetch(
            format!("/guilds/{space}/templates"),
            |templates: Vec<wire::Template>| templates.iter().map(translate::template).collect(),
        )
        .await
    }

    pub async fn create_template(
        &self,
        space: &SpaceId,
        name: &str,
        description: &str,
    ) -> discord_core::Result<Template> {
        self.submit(
            Method::POST,
            format!("/guilds/{space}/templates"),
            json!({ "name": name.trim(), "description": description.trim() }),
            |template: wire::Template| translate::template(&template),
        )
        .await
    }

    pub async fn sync_template(
        &self,
        space: &SpaceId,
        code: &str,
    ) -> discord_core::Result<Template> {
        self.exchange(
            Method::PUT,
            format!("/guilds/{space}/templates/{code}"),
            |request| request,
            |template: wire::Template| Ok(translate::template(&template)),
        )
        .await
    }

    pub async fn delete_template(&self, space: &SpaceId, code: &str) -> discord_core::Result<()> {
        self.remove(format!("/guilds/{space}/templates/{code}"))
            .await
    }

    pub async fn vanity(&self, space: &SpaceId) -> discord_core::Result<Vanity> {
        self.fetch(
            format!("/guilds/{space}/vanity-url"),
            |vanity: wire::Vanity| translate::vanity(&vanity),
        )
        .await
    }

    pub async fn save_vanity(&self, space: &SpaceId, code: &str) -> discord_core::Result<()> {
        self.command(
            Method::PATCH,
            format!("/guilds/{space}/vanity-url"),
            json!({ "code": code.trim() }),
        )
        .await
    }
}
