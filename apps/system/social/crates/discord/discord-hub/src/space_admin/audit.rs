use discord_core::AuditQuery;

use crate::chat::Chat;

impl Chat {
    pub fn load_audit(&mut self, fresh: bool) {
        let admin = self.space_admin();
        let mut query: AuditQuery = (*admin.audit_query).clone();
        query.before = match (fresh, admin.audit.as_ref()) {
            (false, Some(Ok(entries))) => entries.last().map(|entry| entry.id),
            _ => None,
        };
        if fresh {
            self.space_admin_mut().audit.set(None);
        }
        let asked = query.clone();
        self.fetch(
            move |client, space| async move { client.audit_log(&space, &query).await },
            move |admin, loaded| {
                let current = &*admin.audit_query;
                if current.actor != asked.actor || current.action != asked.action {
                    return;
                }
                let page = match loaded {
                    Ok(page) => page,
                    Err(error_message) => return admin.audit.set(Some(Err(error_message))),
                };
                let mut entries = match (asked.before, (*admin.audit).clone()) {
                    (None, _) => Vec::new(),
                    (Some(before), Some(Ok(entries)))
                        if entries.last().map(|entry| entry.id) == Some(before) =>
                    {
                        entries
                    }
                    (Some(_), _) => return,
                };
                admin
                    .audit_end
                    .set(page.len() < discord_core::AUDIT_PAGE as usize);
                entries.extend(page);
                admin.audit.set(Some(Ok(entries)));
            },
        );
    }

    pub fn filter_audit(&mut self, change: impl FnOnce(&mut AuditQuery)) {
        let mut query = (*self.space_admin().audit_query).clone();
        change(&mut query);
        query.before = None;
        self.space_admin_mut().audit_query.set(query);
        self.load_audit(true);
    }
}
