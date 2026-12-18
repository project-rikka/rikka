use crate::chat::Chat;

impl Chat {
    pub fn search_admin_members(&mut self) {
        let query = self.space_admin().docs.search.text().trim().to_owned();
        self.space_admin_mut().member_query = query.clone();
        let asked = query.clone();
        self.fetch(
            move |client, space| async move { client.search_members(&space, &query).await },
            move |admin, page| {
                if admin.member_query == asked {
                    admin.members.set(Some(page));
                }
            },
        );
    }
}
