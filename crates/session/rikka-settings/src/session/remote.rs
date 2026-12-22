use std::ops::RangeInclusive;

use crate::key::Key;
use crate::schema::Schema;

pub const DOMAIN: &str = "rikka.remote";

pub const ENABLED: &str = "enabled";
pub const PORT: &str = "port";
pub const NETWORK: &str = "network";
pub const TAILSCALE: &str = "tailscale";
pub const MAX_BITRATE: &str = "max-bitrate";
pub const SOUND: &str = "sound";
pub const DISPLAY: &str = "display";

pub const ENABLED_DEFAULT: bool = false;
pub const PORT_DEFAULT: i64 = 47900;
pub const NETWORK_DEFAULT: bool = false;
pub const TAILSCALE_DEFAULT: bool = true;
pub const MAX_BITRATE_DEFAULT: i64 = 60;
pub const SOUND_DEFAULT: bool = true;

pub const FIRST_DISPLAY: &str = "";

pub const PORTS: RangeInclusive<i64> = 1024..=65535;
pub const MAX_BITRATES: RangeInclusive<i64> = 5..=300;

#[must_use]
pub fn schema() -> Schema {
    Schema::new(DOMAIN)
        .summary("Remote desktop")
        .key(Key::bool(ENABLED, ENABLED_DEFAULT).summary(
            "Whether to allow remote viewers, which sign in with the account password",
        ))
        .key(
            Key::int(PORT, PORT_DEFAULT)
                .summary("The UDP port viewers connect to")
                .range(PORTS),
        )
        .key(Key::bool(NETWORK, NETWORK_DEFAULT).summary(
            "Whether viewers on the network can connect; this computer and the tailnet are controlled separately",
        ))
        .key(Key::bool(TAILSCALE, TAILSCALE_DEFAULT).summary(
            "Whether viewers on the tailnet can connect",
        ))
        .key(
            Key::int(MAX_BITRATE, MAX_BITRATE_DEFAULT)
                .summary("Maximum video bitrate, in Mbit/s; lower on slow connections")
                .range(MAX_BITRATES),
        )
        .key(Key::bool(SOUND, SOUND_DEFAULT).summary("Whether to send desktop audio"))
        .key(
            Key::string(DISPLAY, FIRST_DISPLAY)
                .summary("Display to share, by connector name; empty for the first display"),
        )
}
