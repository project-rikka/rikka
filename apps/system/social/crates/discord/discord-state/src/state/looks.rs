use discord_core::{
    Abilities, Channel, ChannelId, ChannelNotify, Highlights, Permissions, Space, SpaceNotify,
    Update,
};

use super::notify::{self, Arrival};
use super::permissions::{self, Viewer};
use super::{Guild, Outcome, State, Tracked};
use discord_translate::{self as translate, Reader};
use discord_wire as wire;
use discord_wire::snowflake;
use discord_wire::{ChannelOverride, MuteConfig, notification_level, notify_highlights};

const DEFAULT_LEVEL: u8 = notification_level::ALL;

pub(super) fn silenced(muted: bool, config: Option<&MuteConfig>, now: i64) -> bool {
    muted
        && config
            .and_then(|config| translate::instant(config.end_time.as_deref()))
            .is_none_or(|end| end > now)
}

impl State {
    pub(super) fn track(&mut self, wire: wire::Channel, guild: Option<String>, joined: bool) {
        let shown = match self.channels.remove(&wire.id) {
            Some(old) => {
                if old.guild != guild {
                    self.unindex(old.guild.as_deref(), &wire.id);
                }
                old.shown
            }
            None => None,
        };
        if let Some(guild) = guild.as_deref() {
            self.guild_channels
                .entry(guild.to_owned())
                .or_default()
                .insert(wire.id.clone());
        }
        self.channels.insert(
            wire.id.clone(),
            Tracked {
                wire,
                guild,
                joined,
                shown,
            },
        );
    }

    pub(super) fn channel_now(&self, id: &str) -> Option<Channel> {
        let tracked = self.channels.get(id)?;
        let allowed = self.allowed(tracked);
        let looks = translate::Looks {
            abilities: self.abilities(tracked, allowed),
            permissions: allowed.map_or(Permissions::NONE, Permissions::from_bits),
            muted: self.override_muted(tracked, self.now.unix_ms),
            notify: self.channel_notify(tracked),
            joined: tracked.joined,
        };
        translate::channel(&tracked.wire, tracked.guild.as_deref(), looks)
    }

    pub(super) fn channel_out(&mut self, id: &str, force: bool, outcome: &mut Outcome) {
        let Some(now) = self.channel_now(id) else {
            return;
        };
        let Some(tracked) = self.channels.get_mut(id) else {
            return;
        };
        if force || tracked.shown.as_ref() != Some(&now) {
            tracked.shown = Some(now.clone());
            outcome.update(Update::Channel(now));
        }
    }

    pub(super) fn refresh(&mut self, guild: Option<&str>, outcome: &mut Outcome) {
        let guilds: Vec<String> = match guild {
            Some(guild) => vec![guild.to_owned()],
            None => self.guilds.keys().cloned().collect(),
        };
        for guild in &guilds {
            self.space_out(guild, false, outcome);
        }
        let ids: Vec<String> = match guild {
            Some(guild) => self
                .guild_channels
                .get(guild)
                .map(|ids| ids.iter().cloned().collect())
                .unwrap_or_default(),
            None => self.channels.keys().cloned().collect(),
        };
        for id in ids {
            self.channel_out(&id, false, outcome);
        }
    }

    pub(super) fn space_now(&self, guild: &str) -> Option<Space> {
        let known = self.guilds.get(guild)?;
        let looks = translate::SpaceLooks {
            muted: self.space_muted(guild, self.now.unix_ms),
            unavailable: known.unavailable,
            permissions: Permissions::from_bits(permissions::base(
                &self.viewer(guild, known),
                &known.roles,
            )),
            notify: self.space_notify(guild, known),
        };
        Some(translate::space(guild, &known.properties, looks))
    }

    pub(super) fn space_out(&mut self, guild: &str, force: bool, outcome: &mut Outcome) {
        let Some(now) = self.space_now(guild) else {
            return;
        };
        let Some(known) = self.guilds.get_mut(guild) else {
            return;
        };
        if force || known.shown.as_ref() != Some(&now) {
            known.shown = Some(now.clone());
            outcome.update(Update::Space(now));
        }
    }

    pub(super) fn space_muted(&self, guild: &str, now: i64) -> bool {
        self.notifications
            .get(Some(guild))
            .is_some_and(|settings| silenced(settings.muted, settings.mute_config.as_ref(), now))
    }

    fn space_notify(&self, guild: &str, known: &Guild) -> SpaceNotify {
        let settings = self
            .notifications
            .get(Some(guild))
            .cloned()
            .unwrap_or_default();
        let inherited = settings.message_notifications == notification_level::INHERIT;
        let code = match inherited {
            true => known
                .properties
                .default_message_notifications
                .unwrap_or(DEFAULT_LEVEL),
            false => settings.message_notifications,
        };
        SpaceNotify {
            level: translate::notify_level(code).unwrap_or_default(),
            inherited,
            mute_ends: self.mute_end(settings.muted, settings.mute_config.as_ref()),
            suppress_everyone: settings.suppress_everyone,
            suppress_roles: settings.suppress_roles,
            highlights: match settings.notify_highlights {
                notify_highlights::DISABLED => Highlights::Off,
                notify_highlights::ENABLED => Highlights::On,
                _ => Highlights::Default,
            },
            mobile_push: settings.mobile_push,
            hide_muted_channels: settings.hide_muted_channels,
            mute_events: settings.mute_scheduled_events,
        }
    }

    fn channel_notify(&self, tracked: &Tracked) -> ChannelNotify {
        let entry = self.override_of(tracked.guild.as_deref(), &tracked.wire.id);
        ChannelNotify {
            level: entry.and_then(|entry| translate::notify_level(entry.message_notifications)),
            resolved: translate::notify_level(self.level(tracked)).unwrap_or_default(),
            mute_ends: entry
                .and_then(|entry| self.mute_end(entry.muted, entry.mute_config.as_ref())),
        }
    }

    fn mute_end(&self, muted: bool, config: Option<&MuteConfig>) -> Option<i64> {
        let end = translate::instant(config?.end_time.as_deref())?;
        (muted && end > self.now.unix_ms).then_some(end)
    }

    fn viewer<'a>(&'a self, guild: &'a str, known: &'a Guild) -> Viewer<'a> {
        Viewer {
            user: &self.me.id,
            guild,
            owner: known.properties.owner_id.as_deref(),
            roles: &known.my_roles,
            timed_out: known
                .timeout_until
                .is_some_and(|until| until > self.now.unix_ms),
        }
    }

    fn override_of(&self, guild: Option<&str>, channel: &str) -> Option<&ChannelOverride> {
        self.notifications.channel(guild, channel)
    }

    fn override_muted(&self, tracked: &Tracked, now: i64) -> bool {
        self.override_of(tracked.guild.as_deref(), &tracked.wire.id)
            .is_some_and(|entry| silenced(entry.muted, entry.mute_config.as_ref(), now))
    }

    fn lineage<'a>(&'a self, tracked: &'a Tracked) -> Vec<&'a str> {
        let mut chain = vec![tracked.wire.id.as_str()];
        let mut parent = tracked.wire.parent_id.as_deref();
        while let Some(id) = parent {
            if chain.contains(&id) || chain.len() > 3 {
                break;
            }
            parent = self
                .channels
                .get(id)
                .and_then(|known| known.wire.parent_id.as_deref());
            chain.push(id);
        }
        chain
    }

    pub(super) fn muted_anywhere(&self, tracked: &Tracked, now: i64) -> bool {
        let guild = tracked.guild.as_deref();
        guild.is_some_and(|guild| self.space_muted(guild, now))
            || self.lineage(tracked).into_iter().any(|id| {
                self.override_of(guild, id)
                    .is_some_and(|entry| silenced(entry.muted, entry.mute_config.as_ref(), now))
            })
    }

    pub(super) fn level(&self, tracked: &Tracked) -> u8 {
        let Some(guild) = tracked.guild.as_deref() else {
            return notification_level::ALL;
        };
        let mut levels: Vec<u8> = self
            .lineage(tracked)
            .into_iter()
            .map(|id| {
                self.override_of(Some(guild), id)
                    .map_or(notification_level::INHERIT, |entry| {
                        entry.message_notifications
                    })
            })
            .collect();
        levels.push(
            self.notifications
                .get(Some(guild))
                .map_or(notification_level::INHERIT, |settings| {
                    settings.message_notifications
                }),
        );
        let fallback = self
            .guilds
            .get(guild)
            .and_then(|known| known.properties.default_message_notifications)
            .unwrap_or(DEFAULT_LEVEL);
        let resolved = notify::resolve(&levels, fallback);
        if tracked.wire.is_thread() && !tracked.joined && resolved == notification_level::ALL {
            notification_level::MENTIONS
        } else {
            resolved
        }
    }

    pub(super) fn reader(&self, guild: Option<&str>) -> Reader<'_> {
        let settings = self.notifications.get(guild);
        Reader {
            me: &self.me.id,
            roles: guild
                .and_then(|guild| self.guilds.get(guild))
                .map_or(&[], |known| known.my_roles.as_slice()),
            suppress_everyone: settings.is_some_and(|settings| settings.suppress_everyone),
            suppress_roles: settings.is_some_and(|settings| settings.suppress_roles),
        }
    }

    pub(super) fn arrival(&self, wire: &wire::Message, tracked: Option<&Tracked>) -> Arrival {
        let guild = wire
            .guild_id
            .clone()
            .or_else(|| tracked.and_then(|tracked| tracked.guild.clone()));
        let reader = self.reader(guild.as_deref());
        let author = wire.author.as_ref().map_or("", |author| author.id.as_str());
        let now = self.now.unix_ms;
        Arrival {
            from_me: author == self.me.id,
            from_blocked: self.blocked.contains(author),
            silent: wire.flags & wire::message_flags::SUPPRESS_NOTIFICATIONS != 0,
            private: guild.is_none(),
            busy: self.status() == discord_core::Status::Busy,
            muted: tracked.is_some_and(|tracked| self.muted_anywhere(tracked, now)),
            level: tracked.map_or(notification_level::ALL, |tracked| self.level(tracked)),
            direct: reader.directly(wire),
            everyone: wire.mention_everyone,
            role: reader.by_role(wire),
            suppress_everyone: reader.suppress_everyone,
            suppress_roles: reader.suppress_roles,
        }
    }

    fn allowed(&self, tracked: &Tracked) -> Option<u64> {
        let guild_id = tracked.guild.as_deref()?;
        let Some(guild) = self.guilds.get(guild_id) else {
            return Some(0);
        };
        let viewer = self.viewer(guild_id, guild);
        let base = permissions::base(&viewer, &guild.roles);
        let source = match tracked.wire.is_thread() {
            true => tracked
                .wire
                .parent_id
                .as_deref()
                .and_then(|parent| self.channels.get(parent))
                .map_or(&tracked.wire, |parent| &parent.wire),
            false => &tracked.wire,
        };
        Some(permissions::in_channel(
            &viewer,
            base,
            &source.permission_overwrites,
        ))
    }

    fn abilities(&self, tracked: &Tracked, allowed: Option<u64>) -> Abilities {
        let Some(allowed) = allowed else {
            return permissions::private();
        };
        let locked = tracked.wire.is_thread().then(|| {
            tracked
                .wire
                .thread_metadata
                .as_ref()
                .is_some_and(|metadata| metadata.locked)
        });
        permissions::abilities(allowed, locked)
    }

    pub(super) fn unindex(&mut self, guild: Option<&str>, channel: &str) {
        let Some(guild) = guild else {
            return;
        };
        if let Some(ids) = self.guild_channels.get_mut(guild) {
            ids.remove(channel);
            if ids.is_empty() {
                self.guild_channels.remove(guild);
            }
        }
    }

    pub(super) fn forget_channel(&mut self, id: &str, outcome: &mut Outcome) {
        if let Some(old) = self.channels.remove(id) {
            self.unindex(old.guild.as_deref(), id);
            outcome.update(Update::ChannelGone(snowflake::id::<ChannelId>(id)));
        }
    }
}
