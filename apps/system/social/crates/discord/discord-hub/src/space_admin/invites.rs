use crate::chat::Chat;
use crate::space_admin::Section;

impl Chat {
    pub(super) fn load_invites(&mut self) {
        self.fetch(
            |client, space| async move { client.space_invites(&space).await },
            |admin, invites| admin.invites.set(Some(invites)),
        );
    }

    pub(crate) fn refresh_space_invites(&mut self) {
        if self.space_admin().is_open() && self.space_admin().section() == Section::Invites {
            self.load_invites();
        }
    }

    pub fn revoke_invite(&mut self, key: &str, code: &str) {
        let code = code.to_owned();
        self.act(
            key,
            move |client| {
                let code = code.clone();
                async move { client.revoke_invite(&code).await }
            },
            |chat: &mut Chat, ()| {
                chat.refresh_space_invites();
                chat.refresh_channel_invites();
            },
        );
    }
}
