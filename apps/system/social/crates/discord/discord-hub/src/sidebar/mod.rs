use rikka_app::prelude::*;

pub const WIDTH: f32 = 240.0;

#[derive(State)]
pub struct Sidebar {
    #[untracked]
    pub search: TextDocument,
    pub query: Tracked<String>,
    pub menu_open: Tracked<bool>,
    #[untracked]
    pub place: Place,
}

impl Sidebar {
    pub(crate) fn new() -> Sidebar {
        Sidebar {
            search: TextDocument::new(""),
            query: Tracked::new(String::new()),
            menu_open: Tracked::new(false),
            place: Place::new(),
        }
    }

    pub fn search(&self) -> &TextDocument {
        &self.search
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn menu_open(&self) -> bool {
        *self.menu_open
    }

    pub fn searched(&mut self) {
        let query = self.search.text().trim().to_lowercase();
        self.query.set(query);
    }

    pub fn toggle_menu(&mut self) {
        let open = !*self.menu_open;
        self.menu_open.set(open);
    }

    pub fn close_menu(&mut self) {
        self.menu_open.set(false);
    }
}

impl std::fmt::Debug for Sidebar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Sidebar")
            .field("query", &*self.query)
            .field("menu_open", &*self.menu_open)
            .finish_non_exhaustive()
    }
}
