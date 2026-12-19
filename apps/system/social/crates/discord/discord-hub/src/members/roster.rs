use std::ops::Range;

use discord_core::ChannelId;
use rikka_app::prelude::*;

use crate::chat::Chat;

impl Chat {
    pub fn view_roster(&mut self, channel: &ChannelId, shown: Range<usize>) {
        skip_view();
        let (Ok(start), Ok(end)) = (u32::try_from(shown.start), u32::try_from(shown.end)) else {
            return;
        };
        if let Some(linked) = self.current() {
            linked.client().view_roster(channel, start..end);
        }
    }
}
