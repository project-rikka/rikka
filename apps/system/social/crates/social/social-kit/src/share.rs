#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShareTarget {
    pub service: &'static str,
    pub account: String,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub picture: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedLink {
    pub url: String,
    pub title: String,
}
