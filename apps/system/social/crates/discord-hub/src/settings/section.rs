use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Accounts,
    Voice,
    Notifications,
    Appearance,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Accounts,
        Section::Voice,
        Section::Notifications,
        Section::Appearance,
    ];

    pub fn from_index(index: usize) -> Section {
        Section::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn index(self) -> usize {
        Section::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or_default()
    }

    pub fn title(self) -> Label {
        match self {
            Section::Accounts => tr!("discord.settings.accounts"),
            Section::Voice => tr!("discord.settings.voice"),
            Section::Notifications => tr!("discord.settings.notifications"),
            Section::Appearance => tr!("discord.settings.appearance"),
        }
    }

    pub fn symbol(self) -> MaterialSymbol {
        match self {
            Section::Accounts => MaterialSymbol::MANAGE_ACCOUNTS,
            Section::Voice => MaterialSymbol::HEADSET_MIC,
            Section::Notifications => MaterialSymbol::NOTIFICATIONS,
            Section::Appearance => MaterialSymbol::PALETTE,
        }
    }
}
