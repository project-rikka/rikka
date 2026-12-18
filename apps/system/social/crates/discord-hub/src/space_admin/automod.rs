use discord_core::{AutomodRule, RuleAction, RuleTrigger};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::Prompt;
use crate::space_admin::SpaceAdmin;
use crate::space_admin::docs::{joined, listed};

pub fn trigger_title(trigger: RuleTrigger) -> Label {
    match trigger {
        RuleTrigger::Keyword => tr!("discord.automod.keyword"),
        RuleTrigger::Spam => tr!("discord.automod.spam"),
        RuleTrigger::KeywordPreset => tr!("discord.automod.preset"),
        RuleTrigger::MentionSpam => tr!("discord.automod.mention-spam"),
        RuleTrigger::MemberProfile => tr!("discord.automod.profile"),
    }
}

impl SpaceAdmin {
    pub fn edit_rule(&mut self, change: impl FnOnce(&mut AutomodRule)) {
        if let Some(mut rule) = (*self.rule).clone() {
            change(&mut rule);
            self.rule.set(Some(rule));
        }
    }

    pub fn set_action(&mut self, kind: fn(&RuleAction) -> bool, action: Option<RuleAction>) {
        self.edit_rule(|rule| {
            let at = rule.actions.iter().position(kind);
            match (at, action) {
                (Some(at), Some(action)) => rule.actions[at] = action,
                (Some(at), None) => {
                    rule.actions.remove(at);
                }
                (None, Some(action)) => rule.actions.push(action),
                (None, None) => {}
            }
        });
    }

    fn open_rule(&mut self, rule: AutomodRule) {
        self.docs.rule_name.reset(&rule.name);
        self.docs.rule_keywords.reset(joined(&rule.data.keywords));
        self.docs.rule_patterns.reset(rule.data.patterns.join("\n"));
        self.docs.rule_allowed.reset(joined(&rule.data.allowed));
        let message = rule.actions.iter().find_map(|action| match action {
            RuleAction::Block { message } => message.clone(),
            _ => None,
        });
        self.docs
            .rule_message
            .reset(message.as_deref().unwrap_or_default());
        self.rule.set(Some(rule));
    }

    fn collected_rule(&self) -> Option<AutomodRule> {
        let mut rule = self.rule.as_ref()?.clone();
        rule.name = self.docs.rule_name.text().trim().to_owned();
        let patterns: Vec<String> = self
            .docs
            .rule_patterns
            .text()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        rule.data.keywords = listed(&self.docs.rule_keywords);
        rule.data.patterns = patterns;
        rule.data.allowed = listed(&self.docs.rule_allowed);
        let message =
            Some(self.docs.rule_message.text().trim().to_owned()).filter(|text| !text.is_empty());
        for action in &mut rule.actions {
            if let RuleAction::Block { message: shown } = action {
                *shown = message.clone();
            }
        }
        if rule.trigger == RuleTrigger::MemberProfile {
            rule.actions = vec![RuleAction::BlockInteractions];
        }
        Some(rule)
    }
}

impl Chat {
    pub(super) fn load_rules(&mut self) {
        self.fetch(
            |client, space| async move { client.automod_rules(&space).await },
            |admin, rules| admin.rules.set(Some(rules)),
        );
    }

    pub fn draft_rule(&mut self, trigger: RuleTrigger, existing: Option<AutomodRule>) {
        let rule = existing
            .unwrap_or_else(|| AutomodRule::draft(trigger, trigger_title(trigger).to_string()));
        self.space_admin_mut().open_rule(rule);
    }

    pub fn submit_rule(&mut self) {
        if let Some(rule) = self.space_admin().collected_rule() {
            self.save_rule(rule);
        }
    }

    pub fn save_rule(&mut self, rule: AutomodRule) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        self.space_admin_mut().saving.set(true);
        self.attempt(
            &key,
            move |client| {
                let rule = rule.clone();
                async move { client.save_automod_rule(&space, &rule).await }
            },
            move |chat: &mut Chat, saved: Option<AutomodRule>| {
                chat.admin_saved(space);
                if saved.is_some() {
                    chat.space_admin_mut().rule.set(None);
                    chat.load_rules();
                }
            },
        );
    }

    pub fn ask_delete_rule(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(rule) = self.space_admin().rule.as_ref().and_then(|rule| rule.id) else {
            return;
        };
        self.confirm(
            Prompt {
                title: tr!("discord.automod.delete").to_string(),
                body: tr!("discord.automod.delete-body").to_string(),
                accept: tr!("discord.manage.delete").to_string(),
            },
            move |chat: &mut Chat| {
                chat.act(
                    &key,
                    move |client| async move { client.delete_automod_rule(&space, &rule).await },
                    |chat: &mut Chat, ()| {
                        chat.space_admin_mut().rule.set(None);
                        chat.load_rules();
                    },
                );
            },
        );
    }
}
