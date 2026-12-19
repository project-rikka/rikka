use discord_core::{MessageId, Onboarding, Prompt, PromptOption};
use rikka_app::prelude::*;

use crate::chat::{Chat, now_ms};
use crate::space_admin::{Edited, SpaceAdmin};

fn minted(offset: u64) -> String {
    (MessageId::minted_at(now_ms()).get() + offset).to_string()
}

impl SpaceAdmin {
    pub fn edit_onboarding(&mut self, change: impl FnOnce(&mut Onboarding)) {
        if let Some(Ok(mut edited)) = (*self.onboarding).clone() {
            change(&mut edited.draft);
            self.onboarding.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }

    pub fn edit_prompt(&mut self, at: usize, change: impl FnOnce(&mut Prompt)) {
        self.edit_onboarding(|onboarding| {
            if let Some(prompt) = onboarding.prompts.get_mut(at) {
                change(prompt);
            }
        });
    }

    pub fn open_prompt(&mut self, at: usize) {
        let Some(Ok(edited)) = self.onboarding.as_ref() else {
            return;
        };
        let Some(prompt) = edited.draft.prompts.get(at).cloned() else {
            return;
        };
        self.docs.prompt_title.reset(&prompt.title);
        self.docs.option_titles = prompt
            .options
            .iter()
            .map(|option| TextDocument::new(&option.title))
            .collect();
        self.docs.option_descriptions = prompt
            .options
            .iter()
            .map(|option| TextDocument::new(&option.description))
            .collect();
        self.prompt_at.set(Some(at));
    }

    pub fn add_prompt(&mut self) {
        let mut added = None;
        self.edit_onboarding(|onboarding| {
            onboarding.prompts.push(Prompt {
                id: minted(0),
                title: String::new(),
                options: Vec::new(),
                single_select: false,
                required: false,
                in_onboarding: true,
                dropdown: false,
            });
            added = Some(onboarding.prompts.len() - 1);
        });
        if let Some(at) = added {
            self.open_prompt(at);
        }
    }

    pub fn add_option(&mut self, at: usize) {
        let offset = self.docs.option_titles.len() as u64 + 1;
        self.edit_prompt(at, |prompt| {
            prompt.options.push(PromptOption {
                id: minted(offset),
                title: String::new(),
                description: String::new(),
                emoji: None,
                channels: Vec::new(),
                roles: Vec::new(),
            });
        });
        self.docs.option_titles.push(TextDocument::new(""));
        self.docs.option_descriptions.push(TextDocument::new(""));
    }

    pub fn remove_option(&mut self, at: usize, index: usize) {
        self.edit_prompt(at, |prompt| {
            if index < prompt.options.len() {
                prompt.options.remove(index);
            }
        });
        if index < self.docs.option_titles.len() {
            self.docs.option_titles.remove(index);
            self.docs.option_descriptions.remove(index);
        }
    }
}

impl Chat {
    pub(super) fn load_onboarding(&mut self) {
        self.fetch(
            |client, space| async move { client.onboarding(&space).await },
            |admin, onboarding| admin.onboarding.set(Some(onboarding.map(Edited::new))),
        );
    }

    pub(super) fn save_onboarding(&mut self) {
        self.save_edited(
            |admin| &mut admin.onboarding,
            |client, space, onboarding: Onboarding| async move {
                client
                    .save_onboarding(&space, &onboarding)
                    .await
                    .map(|_| ())
            },
        );
    }
}
