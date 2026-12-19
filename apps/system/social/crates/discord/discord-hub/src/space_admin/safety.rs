use crate::chat::{Chat, now_ms};
use crate::space_admin::SpaceAdmin;

impl Chat {
    pub fn pause_incident(&mut self, directs: bool, until: Option<i64>) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(current) = self
            .space_admin()
            .settings_original()
            .map(|settings| settings.incidents)
        else {
            return;
        };
        let (invites, dms) = match directs {
            true => (current.invites_paused_until, until),
            false => (until, current.directs_paused_until),
        };
        let now = now_ms();
        let invites = invites.filter(|until| *until > now);
        let dms = dms.filter(|until| *until > now);
        self.act(
            &key,
            move |client| async move { client.pause_incidents(&space, invites, dms).await },
            move |chat: &mut Chat, incidents: discord_core::Incidents| {
                if let Some(admin) = chat.admin_for(space) {
                    admin.incidents_changed(incidents);
                }
            },
        );
    }
}

impl SpaceAdmin {
    fn incidents_changed(&mut self, incidents: discord_core::Incidents) {
        if let Some(Ok(mut edited)) = (*self.settings).clone() {
            edited.original.incidents = incidents;
            edited.draft.incidents = incidents;
            self.settings.set(Some(Ok(edited)));
        }
    }
}
