use discord_core::MAX_WELCOME_CHANNELS;
use rikka_app::prelude::*;

#[derive(Debug)]
pub struct Docs {
    pub name: TextDocument,
    pub description: TextDocument,
    pub role_name: TextDocument,
    pub role_emoji: TextDocument,
    pub vanity: TextDocument,
    pub search: TextDocument,
    pub ban_filter: TextDocument,
    pub template_name: TextDocument,
    pub template_description: TextDocument,
    pub upload_name: TextDocument,
    pub upload_tags: TextDocument,
    pub upload_description: TextDocument,
    pub rename: TextDocument,
    pub hook_name: TextDocument,
    pub rule_name: TextDocument,
    pub rule_keywords: TextDocument,
    pub rule_patterns: TextDocument,
    pub rule_allowed: TextDocument,
    pub rule_message: TextDocument,
    pub welcome_description: TextDocument,
    pub welcome_channels: [TextDocument; MAX_WELCOME_CHANNELS],
    pub prompt_title: TextDocument,
    pub option_titles: Vec<TextDocument>,
    pub option_descriptions: Vec<TextDocument>,
}

impl Default for Docs {
    fn default() -> Docs {
        let blank = || TextDocument::new("");
        Docs {
            name: blank(),
            description: blank(),
            role_name: blank(),
            role_emoji: blank(),
            vanity: blank(),
            search: blank(),
            ban_filter: blank(),
            template_name: blank(),
            template_description: blank(),
            upload_name: blank(),
            upload_tags: blank(),
            upload_description: blank(),
            rename: blank(),
            hook_name: blank(),
            rule_name: blank(),
            rule_keywords: blank(),
            rule_patterns: blank(),
            rule_allowed: blank(),
            rule_message: blank(),
            welcome_description: blank(),
            welcome_channels: std::array::from_fn(|_| blank()),
            prompt_title: blank(),
            option_titles: Vec::new(),
            option_descriptions: Vec::new(),
        }
    }
}

pub(super) fn listed(document: &TextDocument) -> Vec<String> {
    document
        .text()
        .split([',', '\n'])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn joined(entries: &[String]) -> String {
    entries.join(", ")
}
