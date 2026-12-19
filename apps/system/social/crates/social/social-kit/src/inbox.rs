#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub service: &'static str,
    pub account: String,
    pub id: String,
    pub title: String,
    pub picture: Option<String>,
    pub preview: String,
    pub at: i64,
    pub unread: u32,
    pub muted: bool,
}

pub fn newest_first(threads: &mut [Thread]) {
    threads.sort_by(|a, b| {
        b.at.cmp(&a.at)
            .then_with(|| a.service.cmp(b.service))
            .then_with(|| a.id.cmp(&b.id))
    });
}
