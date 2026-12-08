use installer_sys::FoundBackup;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Search {
    #[default]
    Idle,
    Searching,
    Found(Vec<FoundBackup>),
}

#[derive(Debug, Default)]
pub(crate) struct Restoring {
    pub(crate) search: Search,
    pub(crate) reading: bool,
}

impl Restoring {
    pub(crate) fn found(&self) -> &[FoundBackup] {
        match &self.search {
            Search::Found(found) => found,
            Search::Idle | Search::Searching => &[],
        }
    }
}
