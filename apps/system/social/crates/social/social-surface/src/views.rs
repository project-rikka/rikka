use std::collections::HashMap;

use rikka_ui::scope_key;
use social_kit::ViewId;

#[must_use]
pub fn here_id(outside: &str) -> ViewId {
    scope_key::<ViewId>().expect(outside)
}

#[must_use]
pub fn here<'views, V>(views: &'views HashMap<ViewId, V>, outside: &str) -> &'views V {
    views.get(&here_id(outside)).expect(outside)
}

pub fn here_mut<'views, V>(views: &'views mut HashMap<ViewId, V>, outside: &str) -> &'views mut V {
    views.get_mut(&here_id(outside)).expect(outside)
}

pub fn ensure<V>(views: &mut HashMap<ViewId, V>, id: ViewId, make: impl FnOnce() -> V) -> bool {
    let known = views.contains_key(&id);
    if !known {
        views.insert(id, make());
    }
    known
}

#[must_use]
pub fn of_account<'views, V: 'views>(
    views: &'views HashMap<ViewId, V>,
    key: &str,
    account_of: impl Fn(&'views V) -> Option<&'views str>,
) -> Vec<ViewId> {
    views
        .iter()
        .filter(|(_, view)| account_of(*view) == Some(key))
        .map(|(id, _)| *id)
        .collect()
}
