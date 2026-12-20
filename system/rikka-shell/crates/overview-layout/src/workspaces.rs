#[must_use]
pub fn listed(
    occupied: impl IntoIterator<Item = usize>,
    showing: usize,
    count: usize,
) -> Vec<usize> {
    let last = occupied.into_iter().fold(showing, usize::max);
    (1..=(last + 1).min(count)).collect()
}

#[must_use]
pub fn stepped(listed: &[usize], showing: usize, step: i32) -> Option<usize> {
    let at = listed.iter().position(|number| *number == showing)?;
    let target = (at as i32 + step).clamp(0, listed.len() as i32 - 1) as usize;
    listed
        .get(target)
        .copied()
        .filter(|number| *number != showing)
}
