use discord_core::{RailMove, Update};

use crate::chat::Chat;

impl Chat {
    pub fn arrange_rail(&mut self, change: RailMove) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        let Some(linked) = self.linked_mut(&key) else {
            return;
        };
        let mut arranged = None;
        linked.change(|store| match store.arranged(&change) {
            Some(folders) => {
                arranged = Some(folders.clone());
                store.apply(Update::Folders(folders))
            }
            None => Vec::new(),
        });
        let Some(folders) = arranged else {
            return;
        };
        self.act(
            &key,
            move |client| {
                let folders = folders.clone();
                async move { client.arrange_folders(folders).await }
            },
            |_: &mut Chat, ()| {},
        );
    }
}
