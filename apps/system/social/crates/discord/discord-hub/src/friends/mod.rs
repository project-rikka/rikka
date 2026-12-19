use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Online,
    All,
    Pending,
    Blocked,
    Add,
}

impl Tab {
    pub const LISTED: [Tab; 4] = [Tab::Online, Tab::All, Tab::Pending, Tab::Blocked];

    pub fn label(self) -> Label {
        match self {
            Tab::Online => tr!("discord.friends.online"),
            Tab::All => tr!("discord.friends.all"),
            Tab::Pending => tr!("discord.friends.pending"),
            Tab::Blocked => tr!("discord.friends.blocked"),
            Tab::Add => tr!("discord.friends.add"),
        }
    }

    pub fn symbol(self) -> MaterialSymbol {
        match self {
            Tab::Online => MaterialSymbol::RADIO_BUTTON_CHECKED,
            Tab::All => MaterialSymbol::GROUP,
            Tab::Pending => MaterialSymbol::SCHEDULE,
            Tab::Blocked => MaterialSymbol::BLOCK,
            Tab::Add => MaterialSymbol::PERSON_ADD,
        }
    }
}

#[derive(State)]
pub struct Friends {
    pub tab: Tracked<Tab>,
    #[untracked]
    pub handle: TextDocument,
    pub outcome: Tracked<Option<Result<(), String>>>,
    #[untracked]
    pub place: Place,
}

impl Friends {
    pub(crate) fn new() -> Friends {
        Friends {
            tab: Tracked::new(Tab::default()),
            handle: TextDocument::new(""),
            outcome: Tracked::new(None),
            place: Place::new(),
        }
    }

    pub fn tab(&self) -> Tab {
        *self.tab
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn outcome(&self) -> Option<&Result<(), String>> {
        self.outcome.as_ref()
    }

    pub fn field(&self) -> &TextDocument {
        &self.handle
    }

    pub fn handle(&self) -> String {
        self.handle.text().trim().to_owned()
    }

    pub fn show(&mut self, tab: Tab) {
        self.outcome.set(None);
        self.tab.set(tab);
    }

    pub(crate) fn answered(&mut self, answer: Result<(), String>) {
        if answer.is_ok() && *self.tab == Tab::Add {
            self.handle.clear();
        }
        self.outcome.set(Some(answer));
    }
}

impl std::fmt::Debug for Friends {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Friends")
            .field("tab", &*self.tab)
            .finish_non_exhaustive()
    }
}
