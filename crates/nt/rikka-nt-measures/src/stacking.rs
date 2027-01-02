//! The order of windows from front to back.

/// What another window is to one a thread in the background places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    /// Of the same thread, or an owner.
    Own,
    Foreground,
    Other,
}

/// Where among the others, given from front to back, a window goes that a
/// thread in the background makes or brings to the top: above its own, or below
/// all of the foreground when it has none.
pub fn place_in_background(others: impl IntoIterator<Item = Kin>) -> usize {
    let mut below_foreground = 0;
    for (place, kin) in others.into_iter().enumerate() {
        match kin {
            Kin::Own => return place,
            Kin::Foreground => below_foreground = place + 1,
            Kin::Other => {}
        }
    }
    below_foreground
}
