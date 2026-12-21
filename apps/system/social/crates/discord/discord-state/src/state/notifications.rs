use std::collections::HashMap;

use discord_wire::{ChannelOverride, GuildSettings};

#[derive(Default)]
pub(super) struct Notifications {
    private: Option<Settings>,
    guilds: HashMap<String, Settings>,
}

struct Settings {
    wire: GuildSettings,
    overrides: HashMap<String, usize>,
}

impl Settings {
    fn new(wire: GuildSettings) -> Settings {
        let mut overrides = HashMap::new();
        for (at, entry) in wire.channel_overrides.iter().enumerate() {
            overrides.entry(entry.channel_id.clone()).or_insert(at);
        }
        Settings { wire, overrides }
    }
}

impl Notifications {
    pub(super) fn from_settings(list: &[GuildSettings]) -> Notifications {
        let mut notifications = Notifications::default();
        for settings in list {
            notifications.insert(settings.clone());
        }
        notifications
    }

    pub(super) fn insert(&mut self, wire: GuildSettings) {
        match wire.guild_id.clone() {
            Some(guild) => {
                self.guilds.insert(guild, Settings::new(wire));
            }
            None => self.private = Some(Settings::new(wire)),
        }
    }

    pub(super) fn get(&self, guild: Option<&str>) -> Option<&GuildSettings> {
        self.settings(guild).map(|settings| &settings.wire)
    }

    pub(super) fn channel(&self, guild: Option<&str>, channel: &str) -> Option<&ChannelOverride> {
        let settings = self.settings(guild)?;
        let at = *settings.overrides.get(channel)?;
        settings.wire.channel_overrides.get(at)
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &GuildSettings> {
        self.private
            .iter()
            .chain(self.guilds.values())
            .map(|settings| &settings.wire)
    }

    fn settings(&self, guild: Option<&str>) -> Option<&Settings> {
        match guild {
            Some(guild) => self.guilds.get(guild),
            None => self.private.as_ref(),
        }
    }
}
