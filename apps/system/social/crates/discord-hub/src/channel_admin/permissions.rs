use discord_core::{Grant, Overwrite, OverwriteTarget, Permissions};

use crate::channel_admin::ChannelAdmin;

impl ChannelAdmin {
    pub fn add_target(&mut self, target: OverwriteTarget) {
        self.edit(|settings| {
            if settings.overwrite(target).is_none() {
                settings.overwrites.push(Overwrite::empty(target));
            }
        });
        self.target.set(Some(target));
    }

    pub fn remove_target(&mut self, target: OverwriteTarget) {
        self.edit(|settings| {
            settings
                .overwrites
                .retain(|overwrite| overwrite.target != target)
        });
        self.target.set(None);
    }

    pub fn set_grant(&mut self, target: OverwriteTarget, permission: Permissions, grant: Grant) {
        self.edit(|settings| {
            let current = settings
                .overwrite(target)
                .copied()
                .unwrap_or_else(|| Overwrite::empty(target));
            let changed = current.with(permission, grant);
            match settings
                .overwrites
                .iter()
                .position(|overwrite| overwrite.target == target)
            {
                Some(at) => settings.overwrites[at] = changed,
                None => settings.overwrites.push(changed),
            }
        });
    }
}
