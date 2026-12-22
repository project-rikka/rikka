use animator_assistant::LibraryQuery;
use animator_library::{Details, Entry};
use rikka_tool::Reply;
use rikka_types::Choice;
use serde_json::{Value as Json, json};

use crate::animator::Animator;

const MOST: usize = 60;

fn entry_json(entry: &Entry) -> Json {
    let mut described = json!({
        "shelf": entry.shelf().slug(),
        "name": &**entry.name(),
        "path": &**entry.path(),
    });
    if !entry.folder().is_empty() {
        described["folder"] = json!(&**entry.folder());
    }
    if let Some(member) = entry.member() {
        described["member"] = json!(member);
    }
    if let Details::Unreadable(reason) = entry.details() {
        described["unreadable"] = json!(&**reason);
    }
    described
}

impl Animator {
    pub(super) fn search_library(&self, query: &LibraryQuery) -> Reply {
        let wanted = query.search.as_deref().unwrap_or_default().to_lowercase();
        let words: Vec<&str> = wanted.split_whitespace().collect();
        let catalog = self.library_catalog();
        let found: Vec<&Entry> = animator_library::Shelf::ALL
            .into_iter()
            .filter(|shelf| query.shelf.is_none_or(|asked| asked == *shelf))
            .flat_map(|shelf| catalog.shelf(shelf).entries())
            .map(AsRef::as_ref)
            .filter(|entry| {
                let named = format!("{} {}", entry.folder(), entry.name()).to_lowercase();
                words.iter().all(|word| named.contains(word))
            })
            .collect();
        Reply::json(&json!({
            "files": found.iter().take(MOST).map(|entry| entry_json(entry)).collect::<Vec<Json>>(),
            "more": found.len().saturating_sub(MOST),
            "folder": self.library_folder(),
        }))
    }
}
