use std::time::Instant;

/// A view of a service that has a clip of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contender<View> {
    pub view: View,
    pub playing: bool,
    /// When the clip was last started or resumed.
    pub resumed: Instant,
}

/// The view whose clip stands for the service: the one resumed last, a playing one first.
#[must_use]
pub fn leading<View>(contenders: impl IntoIterator<Item = Contender<View>>) -> Option<View> {
    contenders
        .into_iter()
        .max_by_key(|contender| (contender.playing, contender.resumed))
        .map(|contender| contender.view)
}
