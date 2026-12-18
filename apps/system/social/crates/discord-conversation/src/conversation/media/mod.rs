mod notice;
mod pictures;

pub(crate) use notice::notice_bar;
pub(crate) use pictures::blurred;

pub(crate) fn open_link(url: &str) {
    if let Err(error) = rikka_open::open(url) {
        tracing::warn!("failed to open link: {error}");
    }
}
