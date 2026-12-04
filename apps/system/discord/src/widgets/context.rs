use std::hash::{DefaultHasher, Hash, Hasher};

use rikka_app::prelude::*;
use rikka_ui::Handler;

pub(crate) fn mark_of(subject: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    subject.hash(&mut hasher);
    hasher.finish()
}

pub(crate) fn context_area(body: impl View, open: Handler<(Anchor,)>) -> Element {
    context_request(body, open.map(|(at,): (Point,)| (Anchor::at(at),)))
        .fill_width()
        .build()
}
